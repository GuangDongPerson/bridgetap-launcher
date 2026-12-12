/**
 * App assembly layer: translates "events from the injection service" into "rendering + motion".
 *
 * Dependencies flow one way:
 *   app.js  →  ui/render.js (draws DOM)
 *           →  ui/motion.js (plays animations)
 *           →  window.bridge (the only place that knows what IPC looks like)
 *
 * render and motion know neither each other nor bridge; the injection module has no idea a frontend exists.
 *
 * 应用装配层：把「注入服务发来的事件」翻译成「渲染 + 动效」。
 *
 * 依赖方向是单向的：
 *   app.js  →  ui/render.js（画 DOM）
 *           →  ui/motion.js（播动画）
 *           →  window.bridge（只有这里知道 IPC 长什么样）
 *
 * render 与 motion 互不认识，也不认识 bridge；注入模块更不知道前端存在。
 */

import * as render from './ui/render.js';
import * as motion from './ui/motion.js';
import * as settingsView from './ui/settings-view.js';
import * as pluginsView from './ui/plugins-view.js';
import { renderStore } from './ui/store-view.js';
import { renderMedia } from './ui/media-view.js';
import { createDragController } from './ui/drag-drop.js';
import { startOnboarding } from './ui/onboarding.js';
import { openHudJoystick } from './ui/hud-joystick.js';
import { createTheme, nextMode } from './ui/theme.js';
import { toast } from './ui/toast.js';
import { renderMarkdown } from './ui/markdown.js';
import { initI18n, applyStatic, t, locale, locales } from './i18n.js';

const bridge = window.bridge;

// Theme: write <html data-mode / data-theme> as soon as the module loads, do not wait for info to come back
// 主题：模块一加载就先把 <html data-mode / data-theme> 写上，别等 info 回来才画
const theme = createTheme();

const refs = {
  grid: document.getElementById('deviceGrid'),
  empty: document.getElementById('emptyState'),
  count: document.getElementById('targetCount'),
  logBody: document.getElementById('logBody'),
  viewDevices: document.getElementById('viewDevices'),
  viewLog: document.getElementById('viewLog'),
  viewPlugins: document.getElementById('viewPlugins'),
  viewPluginDetail: document.getElementById('viewPluginDetail'),
  viewStore: document.getElementById('viewStore'),
  viewReplays: document.getElementById('viewReplays'),
  viewIslands: document.getElementById('viewIslands'),
  viewSettings: document.getElementById('viewSettings'),
  viewAbout: document.getElementById('viewAbout'),
  pluginsGrid: document.getElementById('pluginsGrid'),
  pluginDrop: document.getElementById('pluginDrop'),
  onboard: document.getElementById('onboard'),
  onboardStage: document.getElementById('onboardStage'),
  onboardDots: document.getElementById('onboardDots'),
  onboardBack: document.getElementById('onboardBack'),
  onboardNext: document.getElementById('onboardNext'),
  onboardNextLabel: document.getElementById('onboardNextLabel'),
  onboardSkip: document.getElementById('onboardSkip'),
  pluginDetailPage: document.getElementById('pluginDetailPage'),
  storeBody: document.getElementById('storeBody'),
  btnPluginStore: document.getElementById('btnPluginStore'),
  btnStoreBack: document.getElementById('btnStoreBack'),
  btnStoreRefresh: document.getElementById('btnStoreRefresh'),
  toolbarStats: document.getElementById('toolbarStats'),
  btnPluginImport: document.getElementById('btnPluginImport'),
  btnPluginFolder: document.getElementById('btnPluginFolder'),
  appSettingsBody: document.getElementById('appSettingsBody'),
  eyebrow: document.getElementById('pageEyebrow'),
  headline: document.getElementById('pageHeadline'),
  subhead: document.getElementById('pageSubhead'),
  segmented: document.querySelector('.segmented'),
  segmentTrack: document.querySelector('.segmented__track'),
  segments: Array.from(document.querySelectorAll('.segmented__item')),
  btnRefresh: document.getElementById('btnRefresh'),
  btnInject: document.getElementById('btnInject'),
  btnLabel: document.querySelector('#btnInject .btn__label'),
  btnTheme: document.getElementById('btnTheme'),
  btnClearLog: document.getElementById('btnClearLog'),
  btnExportLog: document.getElementById('btnExportLog'),
  btnMaximize: document.getElementById('btnMaximize'),
  btnMinimize: document.getElementById('btnMinimize'),
  btnClose: document.getElementById('btnClose'),
  toasts: document.getElementById('toasts'),
  tip: document.getElementById('footerTip'),
  updDialog: document.getElementById('updateDialog'),
  updTitle: document.getElementById('updTitle'),
  updNotes: document.getElementById('updNotes'),
  updStatus: document.getElementById('updStatus'),
  updProg: document.getElementById('updProg'),
  updFill: document.getElementById('updFill'),
  updPct: document.getElementById('updPct'),
  updBytes: document.getElementById('updBytes'),
  updSpeed: document.getElementById('updSpeed'),
  updCancel: document.getElementById('updCancel'),
  updGo: document.getElementById('updGo'),
  mirrorPanel: document.getElementById('mirrorPanel'),
  mirrorHint: document.getElementById('mirrorHint'),
  mirrorList: document.getElementById('mirrorList'),
  modal: document.getElementById('confirmModal'),
  modalScrim: document.getElementById('confirmScrim'),
  modalTitle: document.getElementById('confirmTitle'),
  modalBody: document.getElementById('confirmBody'),
  modalCheckWrap: document.getElementById('confirmCheckWrap'),
  modalCheck: document.getElementById('confirmCheck'),
  modalCheckLabel: document.getElementById('confirmCheckLabel'),
  modalCancel: document.getElementById('confirmCancel'),
  modalOk: document.getElementById('confirmOk')
};

const state = {
  targets: [],
  /** Replays / islands pages: last listing per kind, the game's heartbeat, the replay search text. */
  media: { sharing: new Set(), replay: null, island: null, game: null, filter: '', timer: 0 },
  /**
   * Installed plugins, as last read from the store.
   *
   * 已安装插件，上次从仓库读到的样子。
   */
  plugins: [],
  /** Which plugin's settings page is open; '' when none · 哪个插件的设置页开着，'' 表示没开 */
  selectedPlugin: '',
  /**
   * Fingerprint of the previous process list, used to skip repaints when nothing changed.
   *
   * 上一次进程列表的指纹，用来跳过无变化的重绘
   */
  // null rather than '': the signature of an empty list is also '', so using '' would make the first refresh
  // look like "no change" and be skipped, leaving #targetCount stuck on the hardcoded Chinese line in index.html.
  // null 而不是 ''：空列表的签名也是 ''，用 '' 会让第一次刷新被当成「没变化」直接跳过，
  // #targetCount 就永远停在 index.html 里那句写死的中文上。
  targetSignature: null,
  selectedPid: null,
  view: 'devices',
  scene: 'idle',
  log: [],
  /**
   * Maximum number of lines kept in the log view (from the injector settings).
   *
   * 日志视图最多保留多少行（来自注入器设置）
   */
  logCap: 800,
  /**
   * Settings snapshot: { injector, mod }, fetched once when the settings page is first opened.
   *
   * 设置快照：{ injector, mod }，第一次打开设置页时拉一次
   */
  settings: null,
  /**
   * Version reported by the main process, shown at the bottom of the settings page.
   *
   * 主进程报上来的版本号，设置页底部显示
   */
  version: '',
  /**
   * PID already injected. In one JVM the agent can only be defined once, so while this PID is still present it must not be injected again;
   * once it disappears from the process list (game closed / restarted) it has to be cleared, otherwise "auto inject after restarting the game" never fires.
   *
   * 已经注进去的进程号。同一个 JVM 里 agent 只能定义一次，所以这个 PID 还在就不该再注；
   * 但它一旦从进程列表里消失（游戏被关/重启），就得清掉，否则「重启游戏后自动注入」永远不触发。
   */
  injectedPid: null,
  /**
   * PID being injected this time, used to match it in the attached / failed events.
   *
   * 这一次正在注入的进程号，用来在 attached / failed 事件里对应上
   */
  attemptPid: null,
  /**
   * PID whose injection failed: the same PID is not retried automatically, so one failure does not loop forever.
   *
   * 注入失败过的进程号：同一个 PID 不自动重试，免得失败一次就无限重注
   */
  failedPid: null
};


/* ── Events: from the main process · 事件：来自主进程 ─────── */

const SCENE_OF = {
  [bridge.PHASE.SCANNING]: 'scanning',
  [bridge.PHASE.READY]: 'idle',
  [bridge.PHASE.INJECTING]: 'injecting',
  [bridge.PHASE.ATTACHED]: 'attached',
  [bridge.PHASE.FAILED]: 'failed',
  [bridge.PHASE.IDLE]: 'idle'
};

function handleEvent(message) {
  const { kind, payload } = message || {};
  if (!kind) {
    return;
  }

  if (kind === 'phase') {
    setScene(SCENE_OF[payload.phase] || 'idle');
    return;
  }

  if (kind === 'targets') {
    const targets = payload.targets || [];

    // An injected process disappearing = the player closed / restarted the game. State must be reset here:
    // otherwise scene stays on attached, the auto-inject check is always blocked by this "already injected",
    // and the visible symptom is "after restarting the game a process is found but not injected automatically".
    // 注入过的进程不见了 = 玩家关了/重启了游戏。这时候必须把状态归零：
    // 否则 scene 一直停在 attached，自动注入的判断永远被这个"已经注完"挡掉，
    // 表现出来就是"重启游戏后扫到了进程但不自动注入"。
    const alive = new Set(targets.map((item) => item.pid));
    if (state.injectedPid !== null && !alive.has(state.injectedPid)) {
      state.injectedPid = null;
      state.failedPid = null;
      if (state.scene === 'attached' || state.scene === 'failed') {
        setScene('idle');
      }
    } else if (state.failedPid !== null && !alive.has(state.failedPid)) {
      state.failedPid = null;
    }

    // The background scans every 3 seconds; if the list has not changed, do not repaint — otherwise the cards
    // re-enter every 3 seconds and it flickers unbearably
    // 后台每 3 秒扫一次，列表没变就别重画——否则卡片每 3 秒重新入场一次，闪得没法看
    const signature = targets
      .map((item) => item.pid + ':' + item.client + ':' + item.injectable + ':' + item.title)
      .join('|');
    if (signature === state.targetSignature) {
      maybeScheduleAutoInject();
      return;
    }
    state.targetSignature = signature;
    state.targets = targets;
    const stillThere = state.targets.some((t) => t.pid === state.selectedPid && t.injectable);
    if (!stillThere) {
      state.selectedPid = (state.targets.find((t) => t.injectable) || {}).pid ?? null;
    }
    paintTargets();

    // The selected client changed (Lunar ↔ BLC); the settings page must switch to that client's config file
    // 选中的客户端换了（Lunar ↔ BLC），设置页要跟着换成那个客户端的配置文件
    if (state.view === 'settings') {
      const next = pickModTarget(state.targets);
      const prev = state.settingsTarget || {};
      if (next.pid !== prev.pid) {
        void loadSettings();
      }
    }

    maybeScheduleAutoInject();
    return;
  }

  if (kind === 'output') {
    appendOutput(payload);
    return;
  }

  // A batch is one message for many lines. The follower reads the file on a timer, so a burst is
  // normal; sending one message per line let the tail of a burst overtake its head (three lines
  // arrived 2-3-1), and it also cost one script evaluation per line.
  // 批量是"一条消息带多行"。跟随线程按定时器读文件，一次读到一撮很正常；每行发一条消息时，
  // 这一撮的尾巴会超过头（三行到成了 2-3-1），而且每行都要一次脚本求值。
  if (kind === 'output-batch') {
    const stream = payload && payload.stream;
    const lines = (payload && payload.lines) || [];
    for (const line of lines) {
      appendOutput({ stream, line });
    }
    return;
  }

  if (kind === 'notice') {
    if (payload.elevate) {
      void promptElevation(payload.text);
      return;
    }
    toast(refs.toasts, { level: payload.level || 'info', text: payload.text });
  }
}

/**
 * "You need administrator rights" — with the action that gets them.
 *
 * <p>An access-denied on injection has exactly one real fix, and it is not a message: restarting the
 * launcher elevated. A toast saying so would be ignored, because the user has no obvious way to do
 * it. So the failure becomes a dialog with one button, and that button raises UAC once and comes
 * back with the same arguments.
 *
 * 「你需要管理员权限」——连同拿到它的那个动作。
 *
 * <p>注入被拒只有一种真正的解法，而且它不是一句话：以管理员身份重启启动器。只弹一条浮层说这事
 * 会被忽略，因为用户没有一个显而易见的做法。所以这个失败变成带一个按钮的对话框，按下去弹一次
 * UAC，然后带着同样的参数回来。
 */
async function promptElevation(text) {
  const answer = await openModal({
    title: t('elevate.title'),
    body: text,
    okText: t('elevate.ok'),
    cancelText: t('plugin.cancel')
  });
  if (!answer) {
    return;
  }
  await bridge.relaunchElevated();
}

function paintTip(scene) {
  // Show nothing when idle: the default "join a server and wait 30 seconds" line has been removed.
  // Empty string + hidden, so the <p> margin does not leave a blank strip.
  // 空闲时不显示任何东西：默认那句「先进服务器等 30 秒」已经删了。
  // 空字符串 + hidden，避免 <p> 的 margin 留出一条空白。
  const text =
    scene === 'attached'
      ? t('tip.attached')
      : scene === 'injecting'
        ? t('tip.injecting')
        : '';
  refs.tip.textContent = text;
  refs.tip.hidden = !text;
}

/* ── Custom confirm modal · 自绘确认弹窗 ─────────────────── */

let modalResolver = null;
/** Whether the open dialog shows a checkbox; decides the shape `openModal` resolves. */
let modalHasCheckbox = false;

/**
 * @param {{title:string, body:string, okText:string, cancelText?:string, tone?:'normal'|'danger'}} options
 * @returns {Promise<boolean>} true on confirm, false on cancel · 确认 true，取消 false
 */
/**
 * @param {{title:string, body:string, okText:string, cancelText?:string, tone?:'normal'|'danger',
 *          checkbox?:{label:string, checked?:boolean}}} options
 * @returns {Promise<boolean|{ok:boolean, checked:boolean}>} A dialog with a checkbox resolves an
 *   object, because "confirmed" alone throws away the box. Everything else keeps resolving a boolean.
 *   带勾选框的弹窗 resolve 一个对象——只回 true/false 就把勾选框丢了。其余弹窗仍然回布尔值。
 */
function openModal(options) {
  const tone = options.tone === 'danger' ? 'danger' : 'normal';
  refs.modalTitle.textContent = options.title;
  refs.modalBody.textContent = options.body;
  refs.modalOk.textContent = options.okText;
  refs.modalOk.classList.toggle('modal__btn--danger', tone === 'danger');
  refs.modalOk.classList.toggle('modal__btn--ghost', tone !== 'danger');
  refs.modalCancel.textContent = options.cancelText || '';
  refs.modalCancel.hidden = !options.cancelText;

  const check = options.checkbox;
  modalHasCheckbox = Boolean(check);
  refs.modalCheckWrap.hidden = !modalHasCheckbox;
  if (check) {
    refs.modalCheckLabel.textContent = check.label;
    refs.modalCheck.checked = check.checked === true;
  }

  refs.modal.hidden = false;
  // Force a reflow; otherwise is-open is added right after hidden is removed and the transition never runs
  // 强制一次 reflow，否则 hidden 刚取消就加 is-open，过渡不会跑
  void refs.modal.offsetWidth;
  refs.modal.classList.add('is-open');
  return new Promise((resolve) => {
    modalResolver = resolve;
  });
}

function closeModal(result) {
  refs.modal.classList.remove('is-open');
  window.setTimeout(() => {
    refs.modal.hidden = true;
  }, 240);
  const resolve = modalResolver;
  modalResolver = null;
  if (!resolve) {
    return;
  }
  // Confirming a dialog that carries a checkbox hands back both halves; cancelling stays `false`
  // so every caller's `if (!confirmed) return;` keeps working.
  // 确认带勾选框的弹窗要同时交回两半；取消仍然是 `false`，所有调用方的
  // `if (!confirmed) return;` 照旧成立。
  if (result === true && modalHasCheckbox) {
    resolve({ ok: true, checked: refs.modalCheck.checked });
    return;
  }
  resolve(result);
}

/* ── Update dialog · 更新弹窗 ────────────────────────────── */

let pendingUpdate = null;
let updateBusy = false;
/**
 * Currently selected route: 'direct' or a mirror id; always 'direct' while the mirror panel is closed.
 *
 * 当前选中的线路：'direct' 或镜像 id；镜像面板没打开时恒为 'direct'
 */
let chosenRoute = 'direct';
/**
 * A probe is running; prevents repeated probes from rapid clicks.
 *
 * 测速进行中，避免连点重复探测
 */
let probeBusy = false;
/**
 * Last probe result {routes, results}; reused when the dialog is reopened instead of re-probing every time.
 *
 * 最近一次的测速结果 {routes, results}，弹窗重开时复用，不必每次都重测
 */
let probeCache = null;
/**
 * Route list cache: the copy given by the main process, unchanged for the lifetime of the process.
 *
 * 线路清单缓存：主进程给的那份，整个进程生命周期内不变
 */
let routeIndex = null;
/**
 * Probe round. The user may close the dialog mid-probe (or reopen it for another version), and results from
 * that round must not be written to the UI any more. Incremented at the start of every probe; callbacks that do not match are dropped.
 *
 * 测速轮次。用户可能在测速中途关掉弹窗（或换了一个版本重开），
 * 那一轮回来的结果就不能再往界面上写。每次开测自增，回调里对不上就直接丢弃。
 */
let probeToken = 0;

function paintUpdateStatus(text) {
  refs.updStatus.textContent = text || '';
  refs.updStatus.hidden = !text;
}

/* ── Transfer readout · 下载实时读数 ──────────────────────── */

/** Last sample used to derive the transfer speed · 用来算瞬时速度的上一次采样 */
let progressState = { lastBytes: 0, lastTime: 0, speed: 0 };

function formatBytes(bytes) {
  const n = Number(bytes) || 0;
  if (n < 1024) {
    return n + ' B';
  }
  const units = ['KB', 'MB', 'GB'];
  let value = n / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return (value >= 100 ? value.toFixed(0) : value.toFixed(1)) + ' ' + units[unit];
}

/** Clear the readout before a transfer starts · 传输开始前把读数清零 */
function resetProgress(total) {
  progressState = { lastBytes: 0, lastTime: 0, speed: 0 };
  refs.updFill.style.width = '0%';
  refs.updPct.textContent = '0%';
  refs.updBytes.textContent = total ? '0 B / ' + formatBytes(total) : '';
  refs.updSpeed.textContent = '';
}

/**
 * Paint one progress sample: bar, percent, downloaded/total, current speed.
 *
 * The speed is smoothed (EMA) on purpose — raw per-sample deltas swing between 0 and 20 MB/s and
 * make the number unreadable.
 * 画一次进度：进度条、百分比、已下载/总大小、当前速度。速度做指数平滑，原始逐次差值会在
 * 0 到 20 MB/s 之间乱跳，直接显示没法看。
 */
function paintProgress(received, total) {
  const now = performance.now();
  const pct = total > 0 ? Math.min(100, (received / total) * 100) : 0;

  refs.updFill.style.width = pct.toFixed(1) + '%';
  refs.updPct.textContent = Math.round(pct) + '%';
  refs.updBytes.textContent = total > 0
    ? formatBytes(received) + ' / ' + formatBytes(total)
    : formatBytes(received);

  // Sample at most every 200 ms, and only advance the sample when a speed is actually computed —
  // advancing it on every call would keep the interval under the threshold and the speed would
  // never appear at all.
  // 最多每 200 ms 采一次样，且只有真正算出速度时才推进采样点 ——
  // 每次回调都推进的话间隔永远够不到阈值，速度就永远不会显示。
  if (progressState.lastTime) {
    const seconds = (now - progressState.lastTime) / 1000;
    if (seconds >= 0.2) {
      const delta = received - progressState.lastBytes;
      if (delta >= 0) {
        const instant = delta / seconds;
        progressState.speed = progressState.speed
          ? progressState.speed * 0.6 + instant * 0.4
          : instant;
      }
      progressState.lastBytes = received;
      progressState.lastTime = now;
    }
  } else {
    progressState.lastBytes = received;
    progressState.lastTime = now;
  }

  if (progressState.speed > 0) {
    refs.updSpeed.textContent = formatSpeed(progressState.speed);
  }
}

/**
 * Bytes/sec → human readable; below 1 MB/s show KB, which reads more intuitively.
 *
 * 字节/秒 → 人类可读；低于 1 MB/s 用 KB 显示，读数更直观
 */
function formatSpeed(bytesPerSec) {
  const value = Number(bytesPerSec) || 0;
  if (value >= 1024 * 1024) {
    return (value / 1024 / 1024).toFixed(1) + ' MB/s';
  }
  return Math.max(1, Math.round(value / 1024)) + ' KB/s';
}

/**
 * Failure reason → localised short label; these are all the shapes a user actually runs into.
 *
 * 失败原因 → 本地化短标签；这几种是用户实际会碰到的全部形态
 */
function failureText(result) {
  switch (result.code) {
    case 'timeout':
      return t('update.mirror.timeout');
    case 'http':
      return t('update.mirror.http', result.status || '');
    case 'html':
      return t('update.mirror.notProxy');
    case 'slow':
      return t('update.mirror.slow');
    default:
      return t('update.mirror.failed');
  }
}

/**
 * Draw one route row.
 * Unusable rows are drawn too (greyed out + reason); otherwise the user just sees "one row is missing" and
 * never learns why the route they picked is gone.
 *
 * 画一行线路。
 * 不可用的行也画出来（置灰 + 原因），否则用户只会看到"少了一条"，不知道自己选的那条为什么没了。
 */
function buildMirrorRow(route, result) {
  const row = document.createElement('button');
  row.type = 'button';
  row.className = 'mrow';
  row.dataset.route = route.id;
  row.setAttribute('role', 'radio');

  const radio = document.createElement('span');
  radio.className = 'mrow__radio';
  radio.setAttribute('aria-hidden', 'true');

  const main = document.createElement('span');
  main.className = 'mrow__main';
  const name = document.createElement('span');
  name.className = 'mrow__name';
  name.textContent = route.name;
  const host = document.createElement('span');
  host.className = 'mrow__host';
  host.textContent = route.host;
  main.append(name, host);

  const stats = document.createElement('span');
  stats.className = 'mrow__stats';
  if (!result) {
    const waiting = document.createElement('span');
    waiting.className = 'mrow__stat mrow__stat--bad';
    waiting.textContent = t('update.mirror.pending');
    stats.append(waiting);
    row.disabled = true;
  } else if (!result.ok) {
    const bad = document.createElement('span');
    bad.className = 'mrow__stat mrow__stat--bad';
    bad.textContent = failureText(result);
    stats.append(bad);
    row.disabled = true;
  } else if (result.latency) {
    const ping = document.createElement('span');
    ping.className = 'mrow__stat';
    ping.textContent = result.latency + ' ms';
    const speed = document.createElement('span');
    speed.className = 'mrow__stat';
    speed.textContent = formatSpeed(result.speed);
    stats.append(ping, speed);
  }
  // Direct connection is not probed, latency is empty, so the stats area is left blank by design
  // 直连不测速，latency 为空，统计区自然留白

  row.append(radio, main, stats);
  row.setAttribute('aria-checked', 'false');
  row.addEventListener('click', () => {
    if (row.disabled) {
      return;
    }
    chosenRoute = route.id;
    paintRouteSelection();
    refs.mirrorHint.textContent = t('update.mirror.chosen', route.name);
  });
  return row;
}

function paintRouteSelection() {
  refs.mirrorList.querySelectorAll('.mrow').forEach((row) => {
    const on = row.dataset.route === chosenRoute;
    row.classList.toggle('is-selected', on);
    row.setAttribute('aria-checked', on ? 'true' : 'false');
  });
}

/**
 * Create one row; the direct row is the permanent baseline entry and carries no probe data.
 *
 * 新建一行；直连那行是常驻的基准项，不带测速数据。
 */
function makeDirectRow() {
  return buildMirrorRow(
    { id: 'direct', name: t('update.mirror.direct'), host: 'github.com' },
    { ok: true, latency: null }
  );
}

/**
 * Lay out the waiting rows: direct connection plus one "pending" row per route.
 * List the routes to be probed up front, so the user knows what is being waited on instead of staring at a blank area.
 *
 * 铺等待行：直连 + 每条线路一行"等待中"。
 * 一进来就先把要测的线路列出来，用户知道在等哪几条，而不是对着空白等。
 */
function paintWaitingList(routes) {
  refs.mirrorList.textContent = '';
  refs.mirrorList.append(makeDirectRow());
  for (const route of routes || []) {
    refs.mirrorList.append(buildMirrorRow(route, null));
  }
  paintRouteSelection();
}

/**
 * Update one row's stats area in place, without reflowing or rebuilding the DOM.
 * The key to streaming backfill: when a route finishes, only the numbers on the right of its own row change,
 * other rows do not move, so the list does not jump around during probing.
 *
 * 就地更新某一行的统计区，不重排、不重建 DOM。
 * 流式回填的关键：某条线路测完只动它自己那一行的右侧数字，别的行纹丝不动，
 * 列表就不会在测速过程中跳来跳去。
 */
function updateMirrorRow(result) {
  const row = refs.mirrorList.querySelector('.mrow[data-route="' + result.id + '"]');
  if (!row) {
    return;
  }
  const stats = row.querySelector('.mrow__stats');
  stats.textContent = '';
  if (result.ok) {
    row.disabled = false;
    const ping = document.createElement('span');
    ping.className = 'mrow__stat';
    ping.textContent = result.latency + ' ms';
    const speed = document.createElement('span');
    speed.className = 'mrow__stat';
    speed.textContent = formatSpeed(result.speed);
    stats.append(ping, speed);
  } else {
    row.disabled = true;
    const bad = document.createElement('span');
    bad.className = 'mrow__stat mrow__stat--bad';
    bad.textContent = failureText(result);
    stats.append(bad);
  }
}

/**
 * All probes done: reorder by "usable → speed → latency".
 *
 * This deliberately does **not** change the selection automatically. The default is always the direct
 * connection; whichever route the user clicks is the one used — otherwise you get "shows direct selected
 * but actually went through a third-party proxy", and it happens silently.
 * Only one case moves the selection: the route the user picked turns out unusable, then fall back to direct.
 *
 * 全部测完：按「可用 → 速度 → 延迟」重排。
 *
 * 这里**不**自动改选中项。默认永远是直连，用户点哪条才算哪条——
 * 否则会出现"看着选的是直连、实际走了第三方代理"这种事，而且是静默发生的。
 * 只有一种情况会动选择：用户选中的那条测出来不可用，退回直连。
 */
function settleProbe(results) {
  const usable = (results || []).filter((item) => item.ok);
  refs.mirrorList.textContent = '';
  refs.mirrorList.append(makeDirectRow());
  for (const item of results || []) {
    refs.mirrorList.append(buildMirrorRow(
      { id: item.id, name: item.name, host: item.host },
      item
    ));
  }

  if (chosenRoute !== 'direct' && !usable.some((item) => item.id === chosenRoute)) {
    chosenRoute = 'direct';
  }
  refs.mirrorHint.textContent = usable.length
    ? t('update.mirror.pick')
    : t('update.mirror.allFailed');
  paintRouteSelection();
}

function setProbing(on) {
  probeBusy = on;
  refs.mirrorPanel.classList.toggle('is-probing', on);
  if (on) {
    refs.mirrorHint.textContent = t('update.mirror.probing');
  }
}

/**
 * Expand the mirror panel and start probing.
 *
 * Timing: expand → lay out waiting rows → send requests; each finished route is backfilled in place, and once
 * everything is back the list is reordered + the fastest picked. Expanding before requesting matters — the user
 * sees the list move within 100ms of clicking, instead of staring at a button for 12 seconds.
 *
 * 展开镜像面板并测速。
 *
 * 时序：展开 → 铺等待行 → 发请求；每测完一条就地回填，全部回来再重排 + 自动选最快。
 * 先展开再请求很重要——用户点下去 100ms 内就能看到列表动起来，而不是盯着按钮等 12 秒。
 */
async function openMirrorPanel() {
  if (!pendingUpdate || probeBusy || updateBusy) {
    return;
  }
  const assetUrl = pendingUpdate.asset && pendingUpdate.asset.url;
  if (!assetUrl) {
    return;
  }

  refs.mirrorPanel.hidden = false;
  refs.updDialog.classList.add('is-mirroring');

  if (probeCache) {
    settleProbe(probeCache);
    return;
  }

  setProbing(true);

  // The route list has a single source, the main process; the renderer does not hardcode its own — adding/removing routes only touches updater.js
  // 线路清单是主进程的唯一来源，渲染层不自己写死一份——加/删线路只改 updater.js
  let routes = routeIndex || [];
  try {
    routeIndex = await window.bridge.update.routes();
    routes = routeIndex;
  } catch {
    // If the list cannot be fetched, show only the direct connection and fill in rows from the results afterwards
    // 拿不到清单就只显示直连，测完再按结果补行
  }
  paintWaitingList(routes);

  const token = ++probeToken;
  // Probe and fill as we go: the main process pushes one result per finished route, and this only updates that row's stats
  // 边测边填：主进程每测完一条推一条，这里只更新对应那一行的右侧统计
  const off = window.bridge.update.onMirror((result) => {
    if (token === probeToken) {
      updateMirrorRow(result);
    }
  });

  let results = [];
  try {
    const reply = await window.bridge.update.probeMirrors(assetUrl);
    if (!reply || !reply.ok) {
      refs.mirrorHint.textContent = t('update.mirror.probeFailed', (reply && reply.error) || '');
    } else {
      results = reply.results || [];
    }
  } catch (error) {
    refs.mirrorHint.textContent = t('update.mirror.probeFailed', error.message);
  } finally {
    off();
  }

  // The dialog was closed or a new round started: discard this batch of results
  // 弹窗已经关掉或重新开了一轮：这一批结果作废
  if (token !== probeToken) {
    return;
  }
  probeCache = results;
  setProbing(false);
  settleProbe(results);
}

/**
 * Reset the mirror-related state when the dialog closes, so the next open is clean.
 *
 * 关掉弹窗时把镜像相关状态复位，下次打开是干净的
 */
function resetMirrorPanel() {
  refs.mirrorPanel.hidden = true;
  refs.mirrorPanel.classList.remove('is-probing');
  refs.updDialog.classList.remove('is-mirroring');
  refs.mirrorList.textContent = '';
  refs.mirrorHint.textContent = '';
  chosenRoute = 'direct';
  probeCache = null;
  probeBusy = false;
  // Invalidate the round still in flight, so it is not written back into the cleared list
  // 让还在飞的那一轮结果失效，别写回已经清空的列表
  probeToken += 1;
}

function showUpdate(update) {
  pendingUpdate = update;
  updateBusy = false;
  resetMirrorPanel();
  refs.updTitle.textContent = t('update.title', update.version);
  // Release notes are Markdown. `renderMarkdown` escapes its input before parsing, so what lands in
  // `innerHTML` only ever contains tags it wrote itself.
  // 更新说明是 Markdown。`renderMarkdown` 先转义再解析，所以进 `innerHTML` 的内容里只会有它自己写的标签。
  const notes = update.notes || '';
  if (notes.trim()) {
    refs.updNotes.innerHTML = renderMarkdown(notes);
  } else {
    refs.updNotes.textContent = t('update.notesEmpty');
  }
  refs.updProg.hidden = true;
  resetProgress(0);
  paintUpdateStatus('');
  refs.updCancel.textContent = t('update.cancel');
  refs.updGo.textContent = t('update.go');
  refs.updGo.disabled = false;
  refs.updCancel.disabled = false;
  if (!refs.updDialog.open) {
    refs.updDialog.showModal();
  }
  // There is no separate "open routes" entry any more: the panel is laid out and probing starts as soon as the dialog appears
  // 没有单独的"打开线路"入口了：弹窗一出来就把线路铺开并开始测速
  void openMirrorPanel();
}

function closeUpdate() {
  if (refs.updDialog.open) {
    refs.updDialog.close();
  }
}

async function startUpdate() {
  if (!pendingUpdate || updateBusy) {
    return;
  }
  updateBusy = true;
  refs.updGo.disabled = true;
  refs.updCancel.disabled = true;
  refs.updProg.hidden = false;
  resetProgress(pendingUpdate.asset && pendingUpdate.asset.size);
  paintUpdateStatus(t('update.downloading'));

  const off = window.bridge.update.onProgress(({ received, total }) => {
    paintProgress(received, total || (pendingUpdate.asset && pendingUpdate.asset.size) || 0);
  });

  try {
    const result = await window.bridge.update.download(pendingUpdate, chosenRoute);
    if (!result.ok) {
      const reason = result.code === 'checksumMismatch'
        ? t('update.checksumMismatch')
        : result.code === 'noChecksum'
          ? t('update.noChecksum')
          : result.code === 'timeout'
            ? t('update.downloadTimeout')
            : result.code === 'stalled'
              ? t('update.downloadStalled')
              : (result.error || t('update.failedUnknown'));
      throw new Error(reason);
    }
    paintUpdateStatus(t('update.applying'));
    refs.updFill.style.width = '100%';
    refs.updPct.textContent = '100%';
    refs.updSpeed.textContent = '';
    const applied = await window.bridge.update.apply(result.file);
    if (!applied.ok) {
      throw new Error(applied.error || t('update.failedUnknown'));
    }
    // The main process exits a few hundred milliseconds later; the script overwrites and relaunches the new version
    // 主进程会在几百毫秒后退出，脚本负责覆盖并拉起新版
  } catch (error) {
    paintUpdateStatus(t('update.failed', error.message));
    refs.updGo.disabled = false;
    refs.updCancel.disabled = false;
    updateBusy = false;
  } finally {
    off();
  }
}

/* ── Automatic update check · 自动检查更新 ───────────────── */

/**
 * Check once per launch, in the background, and speak only when there is something to say.
 *
 * <p>The switch in settings was stored and painted and never read: the only caller of
 * `runUpdateCheck` was the button next to it, so "自动检查更新" meant "there is a switch". A launch
 * that finds an update opens the same dialog the button does; a launch that fails says nothing,
 * because a background check that cannot reach GitHub is not news and a toast about it would be a
 * report of the network, not of the app. The direct route is tried first, then the mirror — silently,
 * since nobody is waiting on this.
 *
 * <p>Deliberately no "checked recently" bookkeeping: one request per launch is nothing, and a
 * timestamp would only create a state that can go wrong.
 *
 * 每次启动在后台查一次，只在有话说的时候说话。
 *
 * <p>设置里那个开关之前只是被存下来、被画出来，从来没被读过：`runUpdateCheck` 唯一的调用者是它旁边
 * 那颗按钮，于是"自动检查更新"的实际含义是"有一个开关"。查到更新就打开和按钮同一个弹窗；查失败什么
 * 都不说——一次连不上 GitHub 的后台检查不是新闻，为它弹提示是在报告网络，不是报告这个应用。先试直连，
 * 再试镜像，全程安静，因为没人在等这个结果。
 *
 * <p>刻意不记"上次检查时间"：每次启动一个请求不算什么，而一个时间戳只会多出一个会出错的状态。
 */
async function autoCheckForUpdate() {
  if (checkBusy) {
    return;
  }
  checkBusy = true;
  try {
    const preferMirror = state.settings && state.settings.injector
      ? state.settings.injector.useMirrorCheck === true
      : false;
    let result = await window.bridge.update.check({ via: preferMirror ? 'mirror' : 'direct' });
    if (!result || !result.ok) {
      if (!preferMirror) {
        result = await window.bridge.update.check({ via: 'mirror' });
      }
    }
    if (result && result.ok && result.update) {
      showUpdate(result.update);
    }
  } catch (error) {
    // Nothing to say: see the comment above.
  } finally {
    checkBusy = false;
  }
}

/**
 * Schedule the automatic check, if this install asked for one.
 *
 * <p>Two guards and a delay. The switch, obviously. Then the tour: a first install is looking at a
 * full-window overlay, and a modal update dialog on top of it is the wrong first impression — the
 * tour's `onDone` schedules the same check once it is over. The 1.8 s delay lets the window paint and
 * the first scan start; an update dialog that arrives before the app looks alive reads as a crash.
 *
 * 安排自动检查，前提是这个安装要它。
 *
 * <p>两道门槛加一段延迟。先是开关。然后是引导：一次新装正看着一个铺满窗口的遮罩，再压上一个更新弹窗
 * 是最差的第一印象——引导的 `onDone` 会在结束之后安排同一次检查。那 1.8 秒让窗口画完、第一次扫描跑起来；
 * 一个在应用看起来还没活过来时出现的更新弹窗，读起来就是崩了。
 */
function maybeAutoUpdateCheck() {
  if (!state.settings || !state.settings.injector) {
    return;
  }
  if (state.settings.injector.autoUpdateCheck === false) {
    return;
  }
  setTimeout(() => {
    if (!refs.onboard.hidden) {
      return;
    }
    void autoCheckForUpdate();
  }, 1800);
}

/* ── Update check · 检查更新 ─────────────────────────────── */

/**
 * A check is running; stops the "retry" button from being spam-clicked into a pile of requests.
 *
 * 正在跑一次检查，防止"重试"按钮被连点叠出一堆请求
 */
let checkBusy = false;

/**
 * Check for updates and explain failures clearly.
 *
 * The three failure kinds are treated separately; otherwise the user just sees a bare "check failed":
 *   · direct timeout (almost always blocked) → dialog offering "retry" or "use a mirror"
 *   · already on a mirror and still timing out  → the mirror is unreachable too; tell the user the network is the problem
 *   · anything else (404 / bad JSON etc.)       → ordinary error toast; switching mirrors will not help
 *
 * 检查更新，并把失败讲清楚。
 *
 * 三种失败要分开对待，不然用户只会看到一句没头没脑的"检查失败"：
 *   · 直连超时（几乎都是被墙）→ 弹窗让用户选"重试"或"改用镜像源"
 *   · 已经走了镜像还超时     → 说明镜像也不通，直接告诉用户网络有问题
 *   · 其它（404/坏 JSON 等）  → 普通错误 toast，换镜像也没用
 *
 * @param {HTMLButtonElement} [button] the "check" button on the settings page, greyed out while running · 设置页那颗"检查"按钮，跑的时候置灰
 * @param {'direct'|'mirror'} [via] when omitted, read the switch from settings · 省略则读设置里的开关
 */
async function runUpdateCheck(button, via) {
  if (checkBusy) {
    return;
  }
  checkBusy = true;
  if (button) {
    button.disabled = true;
  }
  let useMirror = via ? via === 'mirror'
    : (state.settings && state.settings.injector.useMirrorCheck === true);

  try {
    // One "timeout → ask the user → switch route and retry" counts as one round; at most two rounds, to avoid an endless loop
    // 一次"超时 → 问用户 → 换线路重来"算一轮，最多跑两轮，防死循环
    for (let round = 0; round < 2; round += 1) {
      const result = await window.bridge.update.check({ via: useMirror ? 'mirror' : 'direct' });

      if (result.ok) {
        if (result.update) {
          showUpdate(result.update);
        } else {
          toast(refs.toasts, { level: 'info', text: t('update.upToDate') });
        }
        return;
      }

      if (result.code !== 'timeout' && !useMirror) {
        toast(refs.toasts, { level: 'error', text: t('update.checkFailed', result.error || '') });
        return;
      }

      if (useMirror) {
        // Failed even through a mirror: whether timeout or 403, to the user it is "this path does not work",
        // and further splitting by HTTP code only confuses them more
        // 走镜像还失败：不管是超时还是 403，对用户来说都是"这条路走不通"，
        // 再区分 HTTP 码只会让人更糊涂
        toast(refs.toasts, { level: 'error', text: t('update.checkMirrorTimeout') });
        return;
      }

      // Direct timeout: hand the choice to the user
      // 直连超时：把选择权交给用户
      const useMirrorNow = await openModal({
        title: t('update.checkTimeoutTitle'),
        body: t('update.checkTimeoutBody'),
        okText: t('update.checkUseMirror'),
        cancelText: t('update.checkRetry')
      });
      if (useMirrorNow) {
        useMirror = true;
        await saveAppSetting({ useMirrorCheck: true });
        paintSettings();
        continue;
      }
      // Retry direct only once; a further timeout reports the error and exits (rounds exhausted)
      // 只重试一次直连，再超时就报错退出（round 用完）
    }
    toast(refs.toasts, { level: 'error', text: t('update.checkTimeoutAgain') });
  } catch (error) {
    toast(refs.toasts, { level: 'error', text: t('update.checkFailed', error.message) });
  } finally {
    checkBusy = false;
    if (button) {
      button.disabled = false;
    }
  }
}

function setScene(scene) {
  state.scene = scene;
  motion.setScene(scene);
  const selected = state.targets.find((t) => t.pid === state.selectedPid);
  render.renderPrimary(refs.btnInject, refs.btnLabel, {
    scene,
    hasTarget: Boolean(selected && selected.injectable)
  });
  paintTip(scene);

  // Injection started / already done: the countdown is meaningless now
  // 已经开始注入 / 已经注入完，倒计时就没意义了
  if (scene === 'injecting' || scene === 'attached') {
    cancelAutoInject();
  }

  // Remember which PID this round injected into: only once it disappears (game restart) may another injection happen;
  // the failed one is blacklisted, so the same bad process is not retried on every scan.
  // 记下这一轮注进了哪个 PID：它消失（游戏重启）时才允许再注一次；
  // 失败的那一个则拉黑，避免每轮扫描都重试同一个坏进程。
  if (scene === 'attached') {
    state.injectedPid = state.attemptPid;
    state.failedPid = null;
  } else if (scene === 'failed') {
    state.failedPid = state.attemptPid;
    state.injectedPid = null;
  }

  // After a successful injection the agent has already logged its own config path, so pick it up here and
  // the settings page needs no "relocate" click
  // 注入成功后 agent 已经把自己的配置路径写进日志了，顺手学一下，设置页不用再点"重新定位"
  if (scene === 'attached') {
    void relocateModConfig({ quiet: true });
  }
}

/**
 * Fill the log panel from the file, then keep appending whatever the follower streams in.
 *
 * <p>The panel is fed two ways: the follower pushes new lines as they are written, and this reads the
 * tail of `agent.log` when the page opens. Without the second half, opening the log after the game
 * has already been injected shows an empty box — the follower's offset is past everything that
 * happened before the app started. The main process owns the file, so the history is asked for here
 * rather than guessed at.
 *
 * <p>Lines that arrive while the read is in flight are newer than the tail that was just read, so
 * they are appended instead of being overwritten by it.
 *
 * 先用文件把日志面板填满，然后继续追加跟随线程推来的新行。
 *
 * <p>面板有两个来源：跟随线程把新写下的行推过来，而这个函数在页面打开时读一次 `agent.log` 的尾部。
 * 少了后半段，游戏已经注入之后再打开日志页只会看到一个空盒子——跟随线程的偏移早已越过"应用启动之前"
 * 发生的所有事。文件归主进程管，所以历史在这里问它要，而不是猜。
 *
 * <p>读取期间到达的行比刚读到的尾部更新，所以是追加，不是被覆盖。
 */
async function fillLogHistory() {
  if (!bridge || typeof bridge.readLog !== 'function') {
    return;
  }
  const cap = Math.max(200, Number(state.logCap) || 800);
  const before = state.log.length;
  let entries;
  try {
    entries = await bridge.readLog(cap);
  } catch {
    return; // the panel keeps whatever it already has · 面板保留已有内容
  }
  if (!Array.isArray(entries) || !entries.length) {
    return;
  }
  // Navigated away while the read was in flight: the array is still authoritative next time.
  // 读取期间切走了：这个数组下次仍然有效，先不碰它。
  if (state.view !== 'log') {
    return;
  }
  const lines = entries.map((entry) => (entry && typeof entry.line === 'string' ? entry.line : ''));
  const arrived = state.log.slice(before);
  state.log = lines.concat(arrived).slice(-cap);
  render.renderLog(refs.logBody, state.log);
}

function appendOutput({ stream, line }) {  state.log.push(line);
  const cap = Math.max(200, Number(state.logCap) || 800);
  if (state.log.length > cap) {
    state.log.splice(0, state.log.length - cap);
  }
  if (state.view !== 'log') {
    return;
  }
  const node = render.appendLog(refs.logBody, { stream, line });
  motion.animateLine(node);
}

/* ── Painting · 绘制 ─────────────────────────────────────── */

function paintTargets() {
  const cards = render.renderTargets(
    { grid: refs.grid, empty: refs.empty, count: refs.count },
    state.targets,
    state.selectedPid
  );
  motion.stagger(cards);
  cards.forEach(bindCard);
  const selected = state.targets.find((t) => t.pid === state.selectedPid);
  render.renderPrimary(refs.btnInject, refs.btnLabel, {
    scene: state.scene,
    hasTarget: Boolean(selected && selected.injectable)
  });
}

function bindCard(card) {
  const pid = Number(card.dataset.pid);
  motion.trackPointer(card);

  card.addEventListener('click', (event) => {
    if (state.scene === 'injecting') {
      return;
    }
    const target = state.targets.find((t) => t.pid === pid);
    motion.ripple(event, card, 'dark');
    if (!target) {
      return;
    }
    if (!target.injectable) {
      toast(refs.toasts, {
        level: 'info',
        text: t('device.unverifiedNote', target.client)
      });
    }
    state.selectedPid = pid;
    paintTargets();
  });

  card.addEventListener('dblclick', () => {
    if (state.scene !== 'injecting' && state.scene !== 'attached') {
      void startInject();
    }
  });
}

/* ── Interaction · 交互 ──────────────────────────────────── */

/**
 * About page text: two hardcoded sets, one picked by UI language.
 * Deliberately kept out of the i18n json and off t() — the credits and links on this page do not go through translation.
 *
 * 关于页文案：硬编码两套，按界面语言二选一。
 * 刻意不放进 i18n json、不走 t()——这一页的署名和链接不参与翻译流程。
 */
const ABOUT_TEXT = {
  zh: {
    tab: '关于',
    headline: '关于',
    injectorAuthor: '启动器作者：RareKoKo',
    modAuthor: '原模组作者：sggn',
    originalProject: '原项目地址',
    thisProject: '本项目地址',
    fontCredit: '界面字体 MiSans · 小米科技'
  },
  en: {
    tab: 'About',
    headline: 'About',
    injectorAuthor: 'Launcher author: RareKoKo',
    modAuthor: 'Original mod author: sggn',
    originalProject: 'Original project',
    thisProject: 'This project',
    fontCredit: 'UI typeface MiSans, by Xiaomi'
  }
};

function aboutLang() {
  return String(locale() || '').toLowerCase().startsWith('zh') ? 'zh' : 'en';
}

function renderAbout() {
  const pack = ABOUT_TEXT[aboutLang()];
  // The tab text is refreshed on this page too; order does not matter, querySelectorAll picks up all of them
  // tab 的文字也在这一页刷；顺序无所谓，querySelectorAll 都能拿到
  document.querySelectorAll('[data-about]').forEach((node) => {
    node.textContent = pack[node.dataset.about] || '';
  });
  refs.viewAbout.querySelectorAll('[data-about-title]').forEach((node) => {
    const text = pack[node.dataset.aboutTitle] || '';
    node.title = text;
    node.setAttribute('aria-label', text);
  });
}

/**
 * Page header text per view; the tone of the devices page differs from the other two, so do not share one set.
 *
 * 每个视图的页头文案；设备和其它两个页面的语气不一样，别共用一套。
 */
const HEADER_COPY = {
  devices: { eyebrow: 'XELUN · EXTERNAL LAUNCHER', headline: 'view.devices.headline', subhead: null },
  log: { eyebrow: 'RUNTIME · AGENT LOG', headline: 'view.log.headline', subhead: null },
  plugins: { eyebrow: 'PLUGINS · EXTENSIONS', headline: 'view.plugins.headline', subhead: null },
  'plugin-detail': { eyebrow: 'PLUGINS · EXTENSIONS', headline: 'view.pluginDetail.headline', subhead: null },
  store: { eyebrow: 'PLUGINS · STORE', headline: 'view.store.headline', subhead: null },
  replays: { eyebrow: 'BRIDGETAP · REPLAYS', headline: 'view.replays.headline', subhead: null },
  islands: { eyebrow: 'BRIDGETAP · ISLANDS', headline: 'view.islands.headline', subhead: null },
  settings: { eyebrow: 'SETTINGS · LAUNCHER & MOD', headline: 'view.settings.headline', subhead: null },
  about: { eyebrow: 'ABOUT · CREDITS', headlineText: { zh: '关于', en: 'About' }, subhead: null }
};

function paintHeader(view) {
  const copy = HEADER_COPY[view] || HEADER_COPY.devices;
  // A plugin's settings page names the plugin it configures — the only page whose eyebrow is about
  // something the user picked rather than about the app
  // 插件设置页的页眉写它所配置的那个插件——这是唯一一页眉说的是用户选中的东西而不是这个应用
  const plugin = view === 'plugin-detail'
    ? state.plugins.find((item) => item.id === state.selectedPlugin)
    : null;
  refs.eyebrow.textContent = plugin
    ? plugin.name + (plugin.version ? ' · v' + plugin.version : '')
    : copy.eyebrow;
  // The about headline is hardcoded text (not in i18n); the other pages still go through t()
  // about 的标题是硬编码文案（不进 i18n），其余页还是走 t()
  refs.headline.textContent = copy.headlineText
    ? copy.headlineText[aboutLang()]
    : t(copy.headline);
  // settings / log / devices have no subhead: blank it + hidden, do not leave a blank strip
  // settings / log / devices 都没有副标题：置空 + hidden，别留一条空白
  const subhead = copy.subhead ? t(copy.subhead) : '';
  refs.subhead.textContent = subhead;
  refs.subhead.hidden = !subhead;
}

function switchView(view) {
  // The controller decides whether this is the user navigating or the drag itself switching pages
  // controller 自己判断这是用户在导航，还是拖拽自己在切页
  if (dragCtl) {
    dragCtl.noteUserNavigation(view);
  }
  state.view = view;
  document.body.dataset.view = view;
  paintHeader(view);
  refs.viewDevices.classList.toggle('is-active', view === 'devices');
  refs.viewLog.classList.toggle('is-active', view === 'log');
  refs.viewPlugins.classList.toggle('is-active', view === 'plugins');
  refs.viewPluginDetail.classList.toggle('is-active', view === 'plugin-detail');
  refs.viewStore.classList.toggle('is-active', view === 'store');
  refs.viewReplays.classList.toggle('is-active', view === 'replays');
  refs.viewIslands.classList.toggle('is-active', view === 'islands');
  refs.viewSettings.classList.toggle('is-active', view === 'settings');
  refs.viewAbout.classList.toggle('is-active', view === 'about');
  // The process counter and its rescan button belong to the device list; every other page showed a
  // pair of numbers about something it does not display.
  // 进程计数和重新扫描属于设备列表；其它页面上那对数字描述的东西，那些页根本不显示。
  refs.toolbarStats.hidden = view !== 'devices';
  // Stay on the current page after a refresh: changing language reloads the whole page, and without the hash it always snaps back to devices
  // 刷新后停在当前页：换语言会整页 reload，不记 hash 就总是弹回设备页
  const hash = '#' + view;
  if (location.hash !== hash) {
    history.replaceState(null, '', hash);
  }
  for (const item of refs.segments) {
    // A plugin's settings page is a child of the Plugins tab, so that tab stays lit while inside it
    // 插件设置页是「插件」标签的子页，在它里面时那个标签仍然亮着
    const active = item.dataset.view === view
      || (view === 'plugin-detail' && item.dataset.view === 'plugins')
      || (view === 'store' && item.dataset.view === 'plugins');
    item.classList.toggle('is-active', active);
    item.setAttribute('aria-selected', active ? 'true' : 'false');
    if (active) {
      motion.slideIndicator(refs.segmentTrack, item);
    }
  }
  if (view === 'log') {
    render.renderLog(refs.logBody, state.log);
    // History comes from the file, live lines come from the follower's stream. Asking for the tail
    // here means the panel is never empty on open — including after a reload, which empties
    // `state.log` while the follower keeps its own offset.
    // 历史来自文件，新行来自跟随线程的流。在这里要一次尾部，面板打开就不会是空的——整页重载之后也一样，
    // 那种情况会把 `state.log` 清空，而跟随线程的偏移仍在。
    void fillLogHistory();
  }
  if (view === 'plugins') {
    void loadPlugins();
  }
  if (view === 'plugin-detail') {
    paintPluginDetail();
  }
  if (view === 'replays' || view === 'islands') {
    void loadMedia(view === 'replays' ? 'replay' : 'island');
  }
  watchMedia(view === 'replays' || view === 'islands');
  if (view === 'settings') {
    void loadSettings();
  }
  if (view === 'about') {
    renderAbout();
  }
}

async function refresh() {
  refs.btnRefresh.disabled = true;
  try {
    await bridge.listTargets();
  } finally {
    refs.btnRefresh.disabled = false;
  }
}

function paintThemeButton() {
  const name = t('injector.theme.' + (theme.mode || 'auto'));
  refs.btnTheme.title = t('win.themeCycle', name);
  refs.btnTheme.setAttribute('aria-label', t('win.themeAria'));
}

/**
 * Cycle auto → light → dark; the main process persists it and syncs system-level dark mode.
 *
 * 自动 → 浅色 → 暗色 循环；主进程负责落盘并同步系统级暗色。
 */
async function cycleTheme() {
  const next = nextMode(theme.mode);
  theme.set(next);
  paintThemeButton();
  try {
    const state = await bridge.setTheme(next);
    theme.sync(state && state.resolved);
  } catch (error) {
    toast(refs.toasts, { level: 'error', text: t('toast.themeSaveFailed', error.message) });
  }
}

/* ── Settings page · 设置页 ─────────────────────────────── */

/**
 * Serialise mod setting writes: when the slider is clicked rapidly only the last result is kept, so a stale reply cannot
 * overwrite newer state.
 *
 * 模组设置的写入串行化：连点滑块时只保留最后一次结果，避免旧回包把新状态盖掉。
 */
let modWriteSeq = 0;

/**
 * Which client's config is being edited.
 *
 * Lunar's and Badlion's config/bridgetap.properties are **two different files** (each has its own CWD),
 * so the PID must be passed along to ask the main process; a blanket "use the last path in the log" will not do —
 * that was the bug before: open Lunar then BLC, settings all went into Lunar's file and BLC did not react at all.
 *
 * 当前要编辑哪个客户端的配置。
 *
 * Lunar 和 Badlion 的 config/bridgetap.properties 是**两个不同文件**（各自的 CWD 不同），
 * 所以必须带上 PID 去问主进程，不能笼统地"用日志里最后那个路径"——
 * 之前就是这个 bug：先开 Lunar 再开 BLC，设置全写进 Lunar 的文件，BLC 一点反应没有。
 */
function currentModTarget() {
  return pickModTarget(state.targets);
}

function pickModTarget(list) {
  const selected = list.find((item) => item.pid === state.selectedPid && item.injectable)
    || list.find((item) => item.injectable)
    || null;
  return selected
    ? { pid: selected.pid, client: selected.client }
    : { pid: null, client: null };
}

/* ── Plugins page · 插件页 ──────────────────────────────── */

/**
 * Read the store and repaint the whole page.
 *
 * <p>Every action (toggle, config write, import, remove) ends here rather than patching the grid in
 * place: the store is the source of truth, and a card that disagrees with its own folder is worse
 * than a repaint.
 *
 * 读仓库并整页重画。
 *
 * <p>每个动作（开关、写配置、导入、删除）都以这里收尾，而不是就地改网格：仓库才是事实来源，
 * 一个和自己目录对不上的格子比重画一次更糟。
 */
/* ── Replays & islands · 回放与岛屿 ────────────────────────────── */

function mediaKind() {
  return state.view === 'islands' ? 'island' : 'replay';
}

async function loadMedia(kind) {
  const [data, game] = await Promise.all([bridge.media.list(kind), bridge.media.game()]);
  state.media[kind] = data && data.ok ? data : { installed: false, items: [] };
  state.media.game = game || null;
  paintMedia(kind);
}

function paintMedia(kind) {
  if (mediaKind() !== kind || (state.view !== 'replays' && state.view !== 'islands')) {
    return;
  }
  const host = kind === 'replay' ? refs.viewReplays : refs.viewIslands;
  const data = state.media[kind] || { installed: true, items: [] };
  renderMedia(host, kind, data, state.media.game, mediaHandlers(kind));
}

/* While a media page is open, follow the game's heartbeat (and new recordings) every few seconds.
   Skipped while the user is typing a new name, which a repaint would throw away. */
/* 媒体页打开期间每几秒跟一次游戏心跳（以及新录下的回放）。用户正在输入新名字时跳过，重绘会把它丢掉。 */
function watchMedia(on) {
  window.clearInterval(state.media.timer);
  state.media.timer = 0;
  if (!on) {
    return;
  }
  state.media.timer = window.setInterval(() => {
    const active = document.activeElement;
    if (active && active.classList && active.classList.contains('media__rename')) {
      return;
    }
    if (active && active.classList && active.classList.contains('media__search')) {
      return;
    }
    void loadMedia(mediaKind());
  }, 4000);
}

function mediaHandlers(kind) {
  const fail = (result) => {
    if (result && result.ok === false) {
      toast(refs.toasts, { level: 'error', text: t('media.error', result.error || '') });
      return true;
    }
    return false;
  };
  const publishReplay = async (item, copyLink) => {
    if (state.media.sharing.has(item.file)) return;
    state.media.sharing.add(item.file);
    paintMedia(kind);
    try {
      const result = await bridge.media.share(item.file);
      if (fail(result)) return;
      if (!copyLink) {
        toast(refs.toasts, { level: 'success', text: t('media.webOpened') });
        return;
      }
      let copied = false;
      try { await navigator.clipboard.writeText(result.url); copied = true; } catch (_) {}
      toast(refs.toasts, { level: 'success', text: t(copied ? 'media.shared' : 'media.sharedOpen') });
    } catch (error) {
      toast(refs.toasts, { level: 'error', text: t('media.error', error.message) });
    } finally {
      state.media.sharing.delete(item.file);
      paintMedia(kind);
    }
  };
  return {
    filter: state.media.filter,
    onFilter(text) {
      state.media.filter = text;
      paintMedia(kind);
      const search = refs.viewReplays.querySelector('.media__search');
      if (search) {
        search.focus();
        search.setSelectionRange(text.length, text.length);
      }
    },
    async request(command) {
      const result = await bridge.media.request(command);
      if (result && result.error === 'plugin-missing') {
        toast(refs.toasts, { level: 'error', text: t('media.missing.title') });
        return;
      }
      if (!fail(result)) {
        toast(refs.toasts, { level: 'success', text: t('media.sent') });
      }
    },
    async rename(item, name) {
      if (!fail(await bridge.media.rename(kind, item.file, name))) {
        await loadMedia(kind);
      }
    },
    async protect(item, on) {
      if (!fail(await bridge.media.protect(item.file, on))) {
        await loadMedia(kind);
      }
    },
    async remove(item) {
      const confirmed = await openModal({
        title: t('media.deleteTitle'),
        body: t('media.deleteBody', item.name),
        okText: t('media.delete'),
        cancelText: t('plugin.cancel'),
        tone: 'danger'
      });
      if (confirmed && !fail(await bridge.media.remove(kind, item.file))) {
        await loadMedia(kind);
      }
    },
    reveal(item) {
      void bridge.media.reveal(kind, item ? item.file : '');
    },
    sharing: state.media.sharing,
    async share(item) {
      return publishReplay(item, true);
    },
    async webViewer(item) {
      return publishReplay(item, false);
    },
    async importFile() {
      const result = await bridge.media.importFile(kind);
      if (result && result.cancelled) {
        return;
      }
      if (!fail(result)) {
        toast(refs.toasts, { level: 'success', text: t('media.importedOk') });
        await loadMedia(kind);
      }
    }
  };
}

async function loadPlugins() {
  try {
    const snapshot = await bridge.listPlugins();
    state.plugins = snapshot.plugins || [];
    // A plugin that disappeared (removed in another window, folder deleted by hand) must not leave
    // its settings page open, or the next write would target something that is gone
    // 已经消失的插件（在另一个窗口删了，或者手动删了目录）不能留着设置页，
    // 否则下一次写入会打到一个不存在的东西上
    if (state.selectedPlugin && !state.plugins.some((item) => item.id === state.selectedPlugin)) {
      state.selectedPlugin = '';
      if (state.view === 'plugin-detail') {
        switchView('plugins');
      }
    }
    paintPlugins();
    if (state.view === 'plugin-detail') {
      paintPluginDetail();
    }
  } catch (error) {
    toast(refs.toasts, { level: 'error', text: t('toast.pluginReadFailed', error.message) });
  }
}

function paintPlugins() {
  pluginsView.renderPluginGrid(refs.pluginsGrid, state.plugins, {
    onToggle: (id, on) => { void togglePlugin(id, on); },
    onOpen: (id) => { openPluginDetail(id); }
  });
}

/**
 * Enter a plugin's settings page.
 *
 * <p>A real page, not a panel unfolding under the grid: settings are the densest thing in the app,
 * and giving them the whole window is what makes the numbers readable at a glance.
 *
 * 进入某个插件的设置页。
 *
 * <p>是真正的页面，不是在网格下面展开的面板：设置是整个应用里最密的东西，给它整个窗口才让人一眼
 * 看清那些数字。
 */
function openPluginDetail(id) {
  state.selectedPlugin = id;
  switchView('plugin-detail');
  // switchView paints from the plugins already in memory; the page it opens may be the first thing
  // the user sees after a launch, so refresh from disk instead of showing whatever was cached
  // switchView 用的是内存里已有的插件列表；这一页可能是启动后用户看到的第一个东西，
  // 所以从磁盘重读一遍，而不是显示缓存里那份
  void loadPlugins();
}

/**
 * Draw whichever plugin's settings page is open.
 *
 * 画当前打开的那个插件的设置页。
 */
function paintPluginDetail() {
  const plugin = state.plugins.find((item) => item.id === state.selectedPlugin);
  if (!plugin) {
    switchView('plugins');
    return;
  }
  pluginsView.renderPluginDetailPage(refs.pluginDetailPage, plugin, {
    onBack: () => switchView('plugins'),
    onOpenFolder: (id) => bridge.openPluginFolder(id),
    onRemove: (id) => { void removePlugin(id); }
  });
  void paintPluginConfig(plugin);
}

/**
 * Draw a plugin's settings into its own page.
 *
 * <p>The table belongs to the plugin, and it is fetched **per page**, not taken from the launcher's
 * start-up snapshot. That snapshot is one file — BridgeTap's — and using it here is what made every
 * plugin's page show BridgeTap's twenty rows: the renderer asked "what are the mod settings?" and
 * there was only ever one answer. A plugin that declares its own field table now gets its own.
 *
 * 把插件的设置画进它自己的页面。
 *
 * <p>字段表属于插件，而且是**按页面**取的，不来自启动器启动时那份快照。那份快照只有一个文件——
 * BridgeTap 的——用它正是「每个插件页都显示 BridgeTap 那二十行」的成因：渲染层问的是「模组设置是
 * 什么」，而这个问题从头到尾只有一个答案。现在，声明了自己字段表的插件就拿到自己的那张。
 *
 * @param {object} plugin described plugin whose page is open · 页面打开的那个插件
 */
async function paintPluginConfig(plugin) {
  if (!plugin.hasConfig) {
    showPageNotice(t('plugin.noConfig'));
    return;
  }
  // No element means the page itself never got a settings slot — a bug here used to leave the whole
  // page empty, so say so instead of returning into a blank screen
  // 拿不到元素说明页面根本没建出设置插槽——这里的 bug 曾让整页空白，所以要说一句，
  // 而不是安静地 return 掉一片空白
  const body = document.getElementById('pluginConfigBody');
  if (!body) {
    showPageNotice(t('plugin.configSlotMissing'));
    return;
  }
  let config = null;
  try {
    config = await bridge.readPluginSettings(plugin.id);
  } catch (error) {
    body.replaceChildren();
    body.append(document.createTextNode(t('plugin.configUnavailable')));
    return;
  }
  // The read is asynchronous; the user can open another plugin's page (or go back) while it runs.
  // Painting now would drop this plugin's rows onto somebody else's page.
  // 这次读取是异步的；它跑的时候用户可能已经打开别的插件页（或返回了）。现在画，就会把这个插件的
  // 行画到别人的页面上。
  if (state.selectedPlugin !== plugin.id) {
    return;
  }
  if (!config || !Array.isArray(config.fields) || config.fields.length === 0) {
    // A slot exists but the plugin declared nothing: one sentence, not a blank panel.
    // 槽建出来了但插件什么都没声明：一句话，而不是一个空白面板。
    body.replaceChildren();
    body.append(document.createTextNode(t('plugin.noConfig')));
    return;
  }
  const rows = document.createElement('div');
  rows.className = 'pdetail__configRows';
  body.replaceChildren(rows);
  settingsView.renderModSettings(rows, config.fields, config.values, (key, value) => {
    void onPluginModChange(plugin.id, key, value);
  }, (field, trigger) => {
    // Action rows carry their own id so a second one can be added later without touching this
    // 动作行自带 id，以后再加一个也不用改这里
    if (field.action === 'hudJoystick') {
      openHudPanel(trigger);
    }
  });
}

/**
 * Persist one change made on a plugin's own settings page.
 *
 * <p>Goes to that plugin's file, not to BridgeTap's. Shares the write sequence number with the
 * settings-page writer so a fast drag on one page cannot have its earlier reply overwrite a later
 * value from the other.
 *
 * 把插件自己设置页上的一处改动落盘。
 *
 * <p>写到那个插件自己的文件，不是 BridgeTap 的。与设置页的写入共用同一个序号，所以一边快速拖动时，
 * 更早的那次回复不可能盖掉另一边更晚的值。
 *
 * @param {string} pluginId
 * @param {string} key
 * @param {unknown} value
 */
async function onPluginModChange(pluginId, key, value) {
  const seq = ++modWriteSeq;
  try {
    const result = await bridge.writePluginSettings(pluginId, { [key]: value });
    if (seq !== modWriteSeq) {
      return; // a newer write is still queued, so this result is discarded · 后面还有一次更新的写入，这次结果作废
    }
    if (!result || !result.ok) {
      toast(refs.toasts, {
        level: 'error',
        text: (result && result.error) || t('toast.modWriteFailed')
      });
    }
  } catch (error) {
    toast(refs.toasts, {
      level: 'error',
      text: t('toast.modWriteFailed') + ' · ' + error.message
    });
  }
}

/**
 * Put one sentence on the plugin settings page when it came up empty.
 *
 * <p>Last resort only: an empty page is indistinguishable from a broken build, and the user has no
 * way to tell which. One line explaining what was missing beats a blank window.
 *
 * 插件设置页空着时，在上面写一句话。
 *
 * <p>只作最后兜底：空白页和"构建坏了"长得一模一样，用户无从分辨。一句说明缺了什么，
 * 好过一个空窗口。
 */
function showPageNotice(text) {
  const page = refs.pluginDetailPage;
  if (page && !page.querySelector('.pdetail__empty')) {
    const note = document.createElement('p');
    note.className = 'pdetail__empty';
    note.textContent = text;
    page.append(note);
  }
}

/** Plugin ids whose "works better with" hint has already been shown this session. */
const recommendedShown = new Set();

async function togglePlugin(id, on) {
  const result = await bridge.setPluginEnabled(id, on);
  if (!result || !result.ok) {
    // A refusal from the gate carries a `code`, and the copy for it lives in the view layer. Falling
    // back to the generic sentence keeps a write failure readable instead of silent.
    // 门禁的拒绝带一个 `code`，对应的文案在视图层。退回通用句子，是为了让写盘失败仍然可读而不是静默。
    const text = (result && pluginsView.refusalText(result)) ||
      t('toast.pluginToggleFailed', (result && result.error) || '');
    if (text) {
      toast(refs.toasts, { level: 'error', text });
    }
  } else {
    const plugin = state.plugins.find((item) => item.id === id);
    toast(refs.toasts, {
      level: 'info',
      text: t(on ? 'plugin.enabledToast' : 'plugin.disabledToast', (plugin && plugin.name) || id)
    });
    // The recommendation is an offer, so it is shown once per plugin per session. Someone who has
    // decided to ignore it will not be asked again on every flip — that only teaches people to stop
    // reading toasts.
    // 推荐是一种建议，所以每个插件每次会话只提示一次。已经决定不管它的人不该每次拨开关都被问一遍——
    // 那只会把人训练成不再读 toast。
    if (on) {
      const notice = pluginsView.recommendedNotice(result);
      if (notice && !recommendedShown.has(id)) {
        recommendedShown.add(id);
        toast(refs.toasts, { level: 'info', text: notice });
      }
    }
  }
  await loadPlugins();
}

/* ── import flow · 导入流程 ─────────────────────────────── */

/**
 * One import at a time.
 *
 * <p>Two imports would fight over the same folder: both would delete the jar the other just wrote,
 * and `findJar()`'s first-match rule would decide the winner by filename. A second drop while one is
 * running gets a sentence, not a race.
 *
 * 一次只装一个。
 *
 * <p>两次导入会抢同一个目录：各自都会删掉对方刚写进去的 jar，最后谁留下由 `findJar()` 的首个匹配
 * 规则按文件名决定。装到一半再拖一个进来，得到的是一句话，不是一场竞态。
 */
let importInFlight = false;

/**
 * Say what went wrong, in the sentence the user needs instead of the string the host returned.
 *
 * <p>The interesting failure is the first one: a `.jar` with no readable descriptor. That is what
 * "not a plugin" means here, and the answer is one fixed sentence rather than
 * `no plugin.json in the jar` — which describes the implementation, not the problem. The rest keep
 * their own wording because they are actionable (a file the antivirus emptied, one over 64 MB, a
 * path that is not a file at all).
 *
 * <p>This function did not exist until now. It was called from three places and defined nowhere, so
 * the inspect failure the drop path produces threw `ReferenceError` inside an async handler and
 * vanished: dropping a jar that was not a plugin produced no message, no note, nothing.
 *
 * 把失败翻译成用户需要的那句话，而不是宿主返回的那个字符串。
 *
 * <p>真正要紧的是第一种：一个读不出描述符的 `.jar`。在这里"不是插件"就是这个意思，给出的是一句
 * 固定的话，而不是 `no plugin.json in the jar`——后者描述的是实现，不是问题。其余几种保留各自的
 * 说法，因为它们可操作（被杀软清空的文件、超过 64 MB、选中的根本不是文件）。
 *
 * <p>这个函数此前不存在：三处调用、零处定义，于是拖入非插件 jar 时 inspect 失败在 async 处理器里
 * 抛 `ReferenceError` 然后凭空消失——不是插件的 jar 得不到任何提示。
 *
 * @param {{ok?:boolean,error?:string}|null} result
 * @returns {string}
 */
function importErrorText(result) {
  const raw = String((result && result.error) || '');
  if (/only \.jar/i.test(raw)) {
    return t('plugin.err.notJar');
  }
  if (/too large/i.test(raw)) {
    return t('plugin.err.tooLarge');
  }
  // No descriptor, an archive that will not open, a descriptor that will not parse: one sentence.
  // 没有描述符、归档打不开、描述符解析不了：一句话。
  if (!raw || /plugin\.json|zip|descriptor|archive/i.test(raw)) {
    return t('plugin.err.invalid');
  }
  return t('plugin.err.failed', raw);
}

async function importPlugin(sourcePath) {
  if (importInFlight) {
    toast(refs.toasts, { level: 'info', text: t('plugin.importBusy') });
    return;
  }

  if (typeof sourcePath === 'string') {
    const checked = await bridge.inspectPlugin(sourcePath);
    if (!checked || !checked.ok) {
      toast(refs.toasts, { level: 'error', text: importErrorText(checked) });
      return;
    }
    const info = checked.info;
    const lines = [
      t('plugin.installBody', info.name, info.version),
      t('plugin.installClients', clientNames(info.clients)),
      t('plugin.installSize', formatBytes(info.size))
    ];
    if (info.replaces) {
      lines.push(t('plugin.installReplaces', info.installedVersion || t('plugin.installUnknownVersion')));
    }
    const answer = await openModal({
      title: t('plugin.installTitle'),
      body: lines.join('\n'),
      okText: t('plugin.installOk'),
      cancelText: t('plugin.cancel')
    });
    if (!answer) {
      return;
    }
  }

  importInFlight = true;
  try {
    const result = await bridge.importPlugin(sourcePath);
    if (result && result.cancelled) {
      return;
    }
    // The list is reloaded before the toast, so the card the message talks about is already on
    // screen when the message appears.
    // 先刷新列表再弹 toast：提示出现时，它说的那张卡片已经在屏幕上了。
    await loadPlugins();
    if (!result || !result.ok) {
      toast(refs.toasts, { level: 'error', text: importErrorText(result) });
      return;
    }
    state.selectedPlugin = result.id;
    toast(refs.toasts, { level: 'success', text: t('plugin.imported') });
  } finally {
    importInFlight = false;
  }
}

/**
 * Read a dropped file as base64.
 *
 * <p>`FileReader.readAsDataURL` is the shortest path that works in every Chromium build WebView2
 * might be: `arrayBuffer()` is newer, and the overhead of a data URL prefix strip is nothing next to
 * a few hundred KB of jar.
 *
 * 把拖进来的文件读成 base64。
 *
 * <p>`FileReader.readAsDataURL` 是 WebView2 可能带的每个 Chromium 版本都能用的最短路径：
 * `arrayBuffer()` 更新一些，而剥掉一个 data URL 前缀的开销，相对几百 KB 的 jar 可以忽略。
 *
 * @param {File} file
 * @returns {Promise<string>}
 */
function readFileBase64(file) {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onerror = () => reject(reader.error || new Error('read failed'));
    reader.onload = () => {
      const text = String(reader.result || '');
      const comma = text.indexOf(',');
      resolve(comma >= 0 ? text.slice(comma + 1) : '');
    };
    reader.readAsDataURL(file);
  });
}

/**
 * Install a dropped file by its bytes.
 *
 * <p>WebView2 does not expose an absolute path for a dropped `File` — `File.path` was an Electron
 * extension — so the drag path cannot reuse the path-based import directly. The host writes the
 * bytes into a staging folder and returns a path; from there it is the *same* inspect → confirm →
 * import sequence the button uses, which is what keeps the two entry points from drifting apart.
 *
 * 用字节安装拖进来的文件。
 *
 * <p>WebView2 不提供拖放 `File` 的绝对路径——`File.path` 是 Electron 的扩展——所以拖放这条路没法直接
 * 复用基于路径的导入。宿主把字节写进暂存目录并回一个路径；从那里开始走的就是按钮用的同一条
 * 检查 → 确认 → 安装流程，两个入口因此不会各自漂移。
 *
 * @param {File} file
 */
async function importDroppedFile(file) {
  const name = String((file && file.name) || '');
  if (!/\.jar$/i.test(name)) {
    toast(refs.toasts, { level: 'error', text: t('plugin.err.notJar') });
    return;
  }
  if (importInFlight) {
    toast(refs.toasts, { level: 'info', text: t('plugin.importBusy') });
    return;
  }
  if (!bridge.stagePluginFile) {
    toast(refs.toasts, { level: 'error', text: t('plugin.err.notJar') });
    return;
  }
  importInFlight = true;
  let staged = null;
  try {
    const data = await readFileBase64(file);
    if (!data) {
      toast(refs.toasts, { level: 'error', text: t('plugin.err.notJar') });
      return;
    }
    staged = await bridge.stagePluginFile(name, data);
  } finally {
    importInFlight = false;
  }
  if (!staged || !staged.ok) {
    toast(refs.toasts, { level: 'error', text: importErrorText(staged) });
    return;
  }
  await importPlugin(staged.path);
}

/* ── plugin store · 插件商店 ─────────────────────────────── */

/**
 * What the store page is showing, and what it is doing.
 *
 * <p>Kept outside `state` because none of it outlives the page's own session: the catalogue is
 * re-fetched on the next open, and an install that finished is remembered only long enough to keep
 * its button from being pressed twice in a row. `token` is how a slow first request is prevented from
 * overwriting a newer one — pressing "刷新" while the first fetch is still in the air must not leave
 * the older answer on screen.
 *
 * 商店页正在显示什么、正在做什么。
 *
 * <p>放在 `state` 之外，因为这里的东西都不比这一页的这次会话活得更久：目录下次打开会重取，"已安装"
 * 只记到足够让按钮不被连按两次。`token` 用来防止一个慢的首次请求覆盖更新的那次——第一次还没回来就按
 * "刷新"，屏幕上不该留下更旧的那个答案。
 */
const storeState = {
  status: 'loading',
  items: [],
  error: '',
  detail: '',
  sample: '',
  installingId: '',
  installed: new Set(),
  token: 0
};

function paintStore() {
  renderStore(refs.storeBody, storeState, {
    onInstall: (item) => {
      void installFromStore(item);
    },
    onRetry: () => {
      void loadStore(true);
    }
  });
  refs.btnStoreRefresh.disabled = storeState.status === 'loading';
}

/**
 * Fetch the catalogue, unless it is already in hand.
 *
 * <p>`loaded` is a flag rather than "did items come back": an empty store is a successful read, and
 * re-fetching it every time the page opens would turn "nobody has published anything yet" into a
 * request per visit.
 *
 * 取目录，除非已经在手上。
 *
 * <p>用 `loaded` 这个标记而不是"拿到了条目吗"：空商店是一次成功的读取，每次打开都重取会把
 * "还没人发布"变成每次访问一次请求。
 */
async function loadStore(force) {
  if (storeState.loaded && !force) {
    paintStore();
    return;
  }
  const token = ++storeState.token;
  storeState.status = 'loading';
  storeState.error = '';
  storeState.detail = '';
  storeState.sample = '';
  paintStore();

  let answer = null;
  try {
    answer = await bridge.storeCatalog();
  } catch (error) {
    answer = { ok: false, kind: 'network', error: String((error && error.message) || error) };
  }
  if (token !== storeState.token) {
    return;
  }

  if (answer && answer.ok === true) {
    storeState.status = 'list';
    storeState.items = Array.isArray(answer.items) ? answer.items : [];
    storeState.loaded = true;
    paintStore();
    return;
  }

  // Two failures, two sentences. "The repository still holds a placeholder" is not a network problem
  // and telling someone to check their connection sends them the wrong way.
  // 两种失败、两句话。"仓库里还是个占位符"不是网络问题，让人去查网络是把人指错方向。
  storeState.status = 'error';
  storeState.loaded = false;
  if (answer && answer.kind === 'invalid') {
    storeState.error = t('store.invalid');
    storeState.detail = t('store.invalidHint');
    storeState.sample = String(answer.sample || '');
  } else {
    storeState.error = t('store.unreachable');
    storeState.detail = String((answer && answer.error) || '');
  }
  paintStore();
}

function openStore() {
  switchView('store');
  void loadStore(false);
}

/**
 * Download one entry and hand it to the ordinary importer.
 *
 * <p>The confirm card is deliberately skipped: pressing "安装" on a card that already shows the name,
 * the version and the description is the confirmation. What the file-based path confirms is *what is
 * about to be installed*, and here the user is looking at it.
 *
 * 下载一条并交给普通导入器。
 *
 * <p>刻意不弹确认卡片：在一张已经写着名字、版本和简介的卡片上按下"安装"，本身就是确认。基于文件的
 * 那条路要确认的是"即将装进去的是什么"，而这里用户正看着它。
 */
async function installFromStore(item) {
  if (storeState.installingId) {
    return;
  }
  storeState.installingId = item.id;
  paintStore();
  let result = null;
  try {
    result = await bridge.storeInstall(item.url);
  } catch (error) {
    result = { ok: false, error: String((error && error.message) || error) };
  }
  storeState.installingId = '';
  if (result && result.ok) {
    storeState.installed.add(item.id);
    paintStore();
    toast(refs.toasts, { level: 'success', text: t('store.installed', item.name) });
    // The grid behind this page is stale now; reloading it here means going back shows the plugin
    // that was just installed rather than the list from before.
    // 后面那张网格此刻已经过期；在这里重载它，返回时看到的就是刚装上的插件，而不是之前那份列表。
    await loadPlugins();
    return;
  }
  paintStore();
  // Same mapping the file path uses: "not a jar", "too large" and "no descriptor" already have
  // sentences, and a store download fails in exactly those ways once the bytes are on disk.
  // 与文件那条路同一套映射：".jar 之外的东西"、"太大"、"没有描述符"都已经有句子了，而一次商店下载
  // 在字节落盘之后失败的方式正是这几种。
  toast(refs.toasts, { level: 'error', text: importErrorText(result) });
}

/* ── drag & drop · 拖拽安装 ─────────────────────────────── */

/**
 * The state machine, wired to this page.
 *
 * @type {ReturnType<typeof createDragController>|null}
 */
let dragCtl = null;

/**
 * Whether a dropped file may be installed at all.
 *
 * <p>The tour covers the window completely, so a jar dragged at a first-time user is dropped onto a
 * screen that has no plugin list to show it in: the frame would flash, the confirm card would open
 * behind the tour, and the install would complete on a page nobody can see. Off until the tour ends
 * — including when it is skipped, since skipping is also a way of being done with it.
 *
 * 拖进来的文件到底能不能装。
 *
 * <p>引导把整个窗口盖满了，新用户此刻拖进来一个 jar，是落在一个没有插件列表可显示的界面上：投放框闪一下、
 * 确认卡片在引导后面打开、安装完成在一个谁也看不见的页面上。引导结束之前一律关掉——跳过也算结束，跳过
 * 同样是一种"弄完了"。
 */
let dragDropEnabled = true;

/** Open or close the import path. · 打开或关闭导入通道。 */
function setDragDropEnabled(on) {
  dragDropEnabled = on;
  // A drag that was already in flight when the tour came up is abandoned, not left half-shown.
  // 引导盖上来时已经在途的那次拖拽直接作废，不留在半显示的状态。
  if (!on && dragCtl && dragCtl.state.active) {
    dragCtl.end(false);
  }
}

/**
 * The `File` from the drop currently being handled.
 *
 * <p>The drag controller is deliberately DOM-free and path-shaped, so the object rides beside it
 * instead of changing its contract.
 *
 * 当前正在处理的那次拖放里的 `File`。
 *
 * <p>拖拽控制器刻意不碰 DOM、只认路径，所以这个对象搭在它旁边，而不是去改它的接口。
 */
let droppedFile = null;

/**
 * Attach the window-level drag listeners.
 *
 * <p>The browser gives a drag operation no "this is over now" event when the pointer goes back to the
 * source application, so leaving the window has to be inferred from the leave counter. Everything
 * else — when to switch pages, when to restore, what a second file means — lives in the controller.
 *
 * 挂上窗口级的拖拽监听。
 *
 * <p>指针回到来源程序时，浏览器不会给这次拖拽任何"结束了"的事件，所以"离开窗口"只能从 leave
 * 计数推断。其余的事——什么时候切页、什么时候还原、再来一个文件算什么——都在 controller 里。
 */
function installDragHandlers() {
  dragCtl = createDragController({
    hasFiles: (event) => {
      const types = event.dataTransfer && event.dataTransfer.types;
      return Boolean(types) && Array.from(types).includes('Files');
    },
    currentView: () => state.view,
    switchView: (view) => switchView(view),
    showHint: () => {
      refs.pluginDrop.hidden = false;
    },
    hideHint: () => {
      refs.pluginDrop.hidden = true;
    },
    // Electron 32 removed File.path; the real path only exists behind this preload call
    // Electron 32 移除了 File.path；真实路径只在这个 preload 调用后面
    // A path is only available from an OS-level drop that the shell handed us directly; inside
    // WebView2 there is none, so the file object itself travels to `importFile` instead, tagged so
    // the two cases cannot be confused.
    // 只有在系统级投放直接交到我们手里时才有路径；WebView2 里没有，所以改成把文件对象本身传到
    // `importFile`，并打上标记，两种情况不会混淆。
    pathForFile: (file) => {
      droppedFile = file;
      const direct = bridge.pathForDroppedFile ? bridge.pathForDroppedFile(file) : '';
      return direct || (bridge.stagePluginFile ? 'dropped:' : '');
    },
    importFile: (filePath) => {
      if (filePath === 'dropped:') {
        const file = droppedFile;
        droppedFile = null;
        if (file) {
          void importDroppedFile(file);
        }
        return;
      }
      void importPlugin(filePath);
    },
    notify: (kind) => {
      if (kind === 'multiple') {
        toast(refs.toasts, { level: 'info', text: t('plugin.oneAtATime') });
        return;
      }
      toast(refs.toasts, { level: 'error', text: t('plugin.err.notJar') });
    },
    // One raise per drag, no lasting state: the host enters and leaves the topmost band back to back,
    // so the window ends up in front of every ordinary window without staying above anything.
    // 每次拖拽只抬一次、不留状态：宿主背靠背地进入并退出 topmost 组，窗口因此落在所有普通窗口之前，
    // 但不留在任何东西之上。
    raiseWindow: () => {
      if (bridge.raiseWindow) {
        void bridge.raiseWindow().catch(() => {});
      }
    }
  });

  window.addEventListener('dragenter', (event) => {
    // preventDefault unconditionally: without it the window navigates to the file:// URL and the
    // whole UI is gone, whether or not this drag is ours
    // 无条件 preventDefault：少了它窗口会直接导航到 file:// 那个 URL，整个界面就没了——
    // 不管这次拖拽是不是我们的
    event.preventDefault();
    // The tour owns the window; there is no plugin page to install into yet.
    // 引导占着窗口，此刻也没有插件页可装进去。
    if (!dragDropEnabled) {
      return;
    }
    dragCtl.onDragEnter(event);
  });

  window.addEventListener('dragover', (event) => {
    // Unconditional. If this is not our drag we still must not show the OS "you cannot drop here"
    // cursor or let the window try to navigate — refusing silently is the window's job later, not
    // the pointer's now.
    // 无条件。就算不是我们的拖拽，也不能让系统画出"这里放不了"的光标、更不能让窗口去导航——
    // 要不要拒绝是后面窗口的事，不是现在指针的事。
    event.preventDefault();
    if (!dragDropEnabled) {
      return;
    }
    const ours = dragCtl.onDragOver(event);
    if (event.dataTransfer && ours) {
      event.dataTransfer.dropEffect = 'copy';
    }
  });

  window.addEventListener('dragleave', (event) => {
    if (!dragDropEnabled) {
      return;
    }
    if (dragCtl.onDragLeave(event)) {
      event.preventDefault();
    }
  });

  window.addEventListener('drop', (event) => {
    // Same reasoning as dragover: swallow every drop, then decide what to do with it
    // 与 dragover 同理：先吃掉所有 drop，再决定拿它干什么
    event.preventDefault();
    // Swallowed, not handled: a drop during the tour changes nothing and says nothing.
    // 吃掉但不处理：引导期间的投放不改变任何东西，也不说任何话。
    if (!dragDropEnabled) {
      return;
    }
    dragCtl.onDrop(event);
  });

  // The about page is credits, not a canvas. A native drag lifts a ghost of the portrait or of the
  // link out of the card and leaves it looking picked up; CSS turns that off for images and anchors,
  // and this is the belt for anything that slips past the stylesheet.
  // 关于页是鸣谢，不是画布。原生拖拽会从卡片里带起头像或链接的幽灵，看着像被拿起来了；样式表已经
  // 对图片和锚点关掉，这一段是给漏过样式表的东西的保险。
  if (refs.viewAbout) {
    refs.viewAbout.addEventListener('dragstart', (event) => {
      event.preventDefault();
    });
  }
}

/** "Badlion, Lunar" for the confirmation dialog. · 确认框里的"Badlion、Lunar"。 */
function clientNames(clients) {
  const names = { blc: 'Badlion', lc: 'Lunar' };
  const list = (clients || []).map((item) => names[item] || String(item).toUpperCase());
  return list.length ? list.join(', ') : t('plugin.anyClient');
}


async function removePlugin(id) {
  const plugin = state.plugins.find((item) => item.id === id);
  const answer = await openModal({
    title: t('plugin.removeTitle'),
    body: t('plugin.removeBody', (plugin && plugin.name) || id),
    okText: t('plugin.remove'),
    cancelText: t('plugin.close'),
    tone: 'danger'
  });
  if (!answer) {
    return;
  }
  const result = await bridge.removePlugin(id);
  if (!result || !result.ok) {
    toast(refs.toasts, { level: 'error', text: t('toast.pluginRemoveFailed', (result && result.error) || '') });
    return;
  }
  if (state.selectedPlugin === id) {
    state.selectedPlugin = '';
  }
  await loadPlugins();
}

async function loadSettings() {
  try {
    const target = currentModTarget();
    const snapshot = await bridge.readSettings(target);
    state.settings = snapshot;
    state.settingsTarget = target;
    state.logCap = snapshot.injector.logLines;
    paintSettings();
    return snapshot;
  } catch (error) {
    toast(refs.toasts, { level: 'error', text: t('toast.settingsReadFailed', error.message) });
    return null;
  }
}

function paintSettings() {
  const snapshot = state.settings;
  if (!snapshot) {
    return;
  }
  const mod = snapshot.mod;
  settingsView.renderAppSettings(refs.appSettingsBody, {
    logLines: snapshot.injector.logLines,
    launchOnStartup: snapshot.injector.launchOnStartup === true,
    autoUpdateCheck: snapshot.injector.autoUpdateCheck !== false,
    useMirrorCheck: snapshot.injector.useMirrorCheck === true,
    // Presence is on by default, so "absent from the file" must read as on — `=== true` would turn
    // every existing install's switch off the first time this page is opened.
    // 状态显示默认是开的，所以"文件里没有这一项"必须读成开——用 `=== true` 会让每一个已装用户第一
    // 次打开这个页面时看到它自己关掉了。
    discordPresence: snapshot.injector.discordPresence !== false,
    theme: snapshot.injector.theme || { mode: theme.mode },
    modPath: mod.path,
    version: state.version || snapshot.injector.version || '',
    autoInject: snapshot.injector.autoInject === true,
    autoInjectDelaySec: snapshot.injector.autoInjectDelaySec,
    appLanguage: snapshot.injector.appLanguage || 'auto',
    // Absent from an older settings file reads as the default the launcher used to have — hiding to
    // the tray — so an unchanged install sees its own behaviour, not a silent switch to quitting.
    // 旧设置文件里没有这一项时读成启动器原本就有的默认行为——藏到托盘——于是没有改过设置的用户看到
    // 的是自己熟悉的行为，而不是悄悄变成退出。
    closeAction: snapshot.injector.closeAction === 'quit' ? 'quit' : 'tray',
    locales: locales()
  }, {
    onLanguage: (code) => {
      // Changing language reloads the whole page: this screen's DOM was all drawn at startup from the old dictionary,
      // and patching parts of it easily misses some
      // 换语言要整页重载：这一屏的 DOM 全是启动时按旧字典画的，局部替换容易漏
      void saveAppSetting({ appLanguage: code }).then(() => location.reload());
    },
    onLogLines: (value) => {
      void saveAppSetting({ logLines: Number(value) });
    },
    onLaunchOnStartup: (on) => {
      void saveAppSetting({ launchOnStartup: on === true });
    },
    onCloseAction: (mode) => {
      void saveAppSetting({ closeAction: mode === 'quit' ? 'quit' : 'tray' });
    },
    onAutoUpdate: (on) => {
      // Turning it on asks for a check now, not on the next launch — after the write, because the
      // check reads the saved value and would otherwise still see the old one.
      // 打开它就立刻查一次，而不是等下次启动——放在写盘之后，因为检查读的是存下来的值，否则读到的还是旧的。
      void saveAppSetting({ autoUpdateCheck: on === true }).then(() => {
        if (on === true) {
          maybeAutoUpdateCheck();
        }
      });
    },
    onMirrorCheck: (on) => {
      void saveAppSetting({ useMirrorCheck: on === true });
    },
    onDiscordPresence: (on) => {
      void saveAppSetting({ discordPresence: on === true });
    },

    onCheckUpdate: (button) => runUpdateCheck(button),
    onAutoInject: (on) => {
      void saveAppSetting({ autoInject: on === true });
    },
    onAutoInjectDelay: (seconds) => {
      void saveAppSetting({ autoInjectDelaySec: seconds });
    },
    onTheme: (mode) => {
      void applyThemeMode(mode);
    },
    onRelocate: () => {
      void relocateModConfig();
    },
    onOpenFolder: (which) => {
      bridge.openFolder(which === 'mod' ? 'mod' : 'logs');
    },
    onUninstall: async () => {
      const answer = await openModal({
        title: t('uninstall.confirmTitle'),
        body: t('uninstall.confirmBody'),
        okText: t('uninstall.confirmAction'),
        cancelText: t('uninstall.cancel'),
        tone: 'danger',
        checkbox: { label: t('uninstall.keepConfig'), checked: false }
      });
      if (!answer) {
        return;
      }
      const keepConfig = answer.checked === true;
      try {
        const result = await bridge.uninstall({ keepConfig });
        if (!result.ok) {
          toast(refs.toasts, { level: 'error', text: t('uninstall.failed', result.error || '') });
          return;
        }
        // The main process exits on its own after 3 seconds; show "done" to the user first
        // 主进程 3 秒后自行退出；这里先把「完成」给用户看到
        await openModal({
          title: t('uninstall.doneTitle'),
          body: t('uninstall.doneBody'),
          okText: t('uninstall.close'),
          tone: 'normal'
        });
        window.close();
      } catch (error) {
        toast(refs.toasts, { level: 'error', text: t('uninstall.failed', error.message) });
      }
    }
  });
}

async function saveAppSetting(patch) {
  try {
    const next = await bridge.writeAppSettings(patch);
    if (state.settings) {
      state.settings.injector = { ...state.settings.injector, ...next };
    }
    state.logCap = next.logLines;
    // The main process rolls the value back when Windows refuses the scheduled task. The switch has
    // already flipped in the DOM, so the screen has to be redrawn from the value that survived —
    // otherwise it keeps showing a state the file does not contain.
    // 主进程在 Windows 拒绝计划任务时会把值回滚。此时开关在 DOM 里已经翻过去了，界面必须按
    // 存下来的值重画——否则它会一直显示着一个文件里并不存在的状态。
    if (next.startupError) {
      toast(refs.toasts, { level: 'error', text: t('toast.startupRegisterFailed', next.startupError) });
      paintSettings();
    }
    // Auto inject was just turned on/off, or the wait time changed: reschedule the countdown right away
    // 刚打开/关掉自动注入、或者改了等待时长，立刻按新设置重排倒计时
    maybeScheduleAutoInject();
  } catch (error) {
    toast(refs.toasts, { level: 'error', text: t('toast.appSaveFailed', error.message) });
  }
}

async function applyThemeMode(mode) {
  theme.set(mode);
  paintThemeButton();
  try {
    const result = await bridge.setTheme(mode);
    theme.sync(result && result.resolved);
  } catch (error) {
    toast(refs.toasts, { level: 'error', text: t('toast.themeSaveFailed', error.message) });
  }
}

/**
 * Mod setting changed: write straight to disk; the agent's 500ms polling picks it up and it takes effect next frame.
 *
 * 模组设置改动：直接落盘，agent 那边 500ms 轮询会捡起来，下一帧生效。
 */
async function onModChange(key, value) {
  const seq = ++modWriteSeq;
  const target = state.settingsTarget || currentModTarget();
  try {
    const result = await bridge.writeModSettings({ [key]: value }, target);
    if (seq !== modWriteSeq) {
      return; // a newer write is still queued, so this result is discarded · 后面还有一次更新的写入，这次结果作废
    }
    if (!result.ok) {
      const failed = result.error || t('toast.modWriteFailed');
      toast(refs.toasts, { level: 'error', text: failed });
      return;
    }
    if (state.settings && state.settings.mod) {
      state.settings.mod.values = result.values;
      if (Array.isArray(result.paths)) {
        state.settings.mod.paths = result.paths;
      }
    }
  } catch (error) {
    toast(refs.toasts, {
      level: 'error',
      text: t('toast.modWriteFailed') + ' · ' + error.message
    });
  }
}

/* ── HUD quick adjust · HUD 快捷调整 ────────────────────── */

/**
 * How often a drag is allowed to reach the disk, in ms.
 *
 * <p>A pointer drag fires at 60–125 Hz, and the agent now re-reads the file every 8 ms while the
 * lease below is alive. Writing on the same 8 ms grid is what keeps the panel glued to the pointer:
 * anything coarser shows up directly as lag, because the agent has nothing newer to read.
 *
 * <p>The cost is bounded by two things rather than by lowering this number: the write only happens
 * when the position actually changed (see `queueHudStickWrite`), and the main process no longer
 * re-reads the file it just wrote to build its reply. One write is ~1.5 KB, so a full second of
 * uninterrupted dragging across two client configs lands around 0.19 MB/s — the same order the
 * 50 ms cadence used to produce with two extra reads per write.
 *
 * 一次拖动最多隔多久落一次盘（毫秒）。
 *
 * <p>指针拖动是 60–125Hz，而 agent 在租约有效期内每 8ms 重读一次文件。按同一个 8ms 网格写，面板
 * 才真正"粘"在指针上：再慢一点就直接表现为延迟，因为 agent 手上没有更新的数据可读。
 *
 * <p>开销靠两件事控制，而不是把这个数字调大：位置没变就不写（见 `queueHudStickWrite`），
 * 主进程也不再为了拼返回值重读刚写完的文件。一次写入约 1.5KB，所以连续拖动一整秒、两份客户端配置
 * 全写，大约 0.19MB/s——和原来 50ms 节奏带着每次两次额外读是同一量级。
 */
const HUD_STICK_INTERVAL = 8;
/**
 * How long a drag write may be skipped when only the lease would be refreshed.
 *
 * <p>Held still with the button down, the position stops changing and there is nothing to put on
 * disk — but the lease still has to stay alive, or the first movement after the pause waits for the
 * agent's next idle tick (500 ms) before it goes fast again. Refreshing it more often than this
 * would just rewrite the same file with the same numbers.
 *
 * 静止按住时，位置不再变化、磁盘上没有新内容可写——但租约必须继续生效，否则停顿后的第一次移动
 * 要等 agent 下一个空闲周期（500ms）才会变快。比这更勤地刷新，只是拿同样的数字重写同一个文件。
 */
const HUD_STICK_LEASE_REFRESH_MS = 400;
/**
 * How far ahead every drag write extends the agent's fast-poll lease.
 *
 * <p>It doubles as the crash guard: if the launcher disappears mid-drag, the agent drops back to its
 * idle cadence on its own once this runs out.
 *
 * 每次拖动写入都把 agent 的快轮询租约推到多久之后。
 *
 * <p>它同时是崩溃兜底：启动器在拖动中消失，租约到期后 agent 自己退回空闲节奏。
 */
const HUD_STICK_LEASE_MS = 1500;
/**
 * Lease written when the panel opens, before the user has grabbed the stick.
 *
 * <p>The agent needs up to one idle tick (500 ms) to notice a new lease, and the hand needs longer
 * than that to travel from the button to the pad — so by the first drag the fast cadence is already
 * running. It expires on its own, so a panel left open does not pin the agent at 20 Hz.
 *
 * 面板打开、用户还没抓摇杆时先写一份租约。
 *
 * <p>agent 最多要一个空闲周期（500ms）才能发现新租约，而手从按钮移到摇杆上比这更久——
 * 所以第一次拖动时快节奏已经跑起来了。它会自己过期，面板开着不管也不会把 agent 钉在快节奏上。
 */
const HUD_STICK_PREWARM_MS = 3000;
/**
 * Lease left behind after the pointer is released: long enough to carry the last write, short enough
 * that the agent is back at 500 ms before the eye can tell.
 *
 * 松手后留下的租约：够把最后那次写入送过去，又短到肉眼还来不及察觉 agent 已经回到 500ms。
 */
const HUD_STICK_TAIL_MS = 150;
let hudStickPending = null;
let hudStickTimer = 0;
let hudStickSentAt = 0;
/**
 * Last position actually written and when it went out.
 *
 * <p>At an 8 ms cadence a slow drag produces many samples that round to the same pair, and a held
 * still pointer produces nothing new at all; rewriting the file for those would be pure I/O. Only
 * the lease still needs refreshing, hence the timestamp.
 *
 * 最后一次真正写出去的位置，以及写出的时刻。
 *
 * <p>8ms 节奏下，慢速拖动会产生大量四舍五入后相同的样本，按住不动更是完全没新值；为这些重写文件
 * 纯粹是白耗 I/O。需要续的只有租约，所以记下了时刻。
 */
let hudStickLast = { x: NaN, y: NaN, at: 0 };
/** One failure toast per panel session: a drag would otherwise stack dozens of them · 每次开面板只提示一次失败 */
let hudStickErrorShown = false;
/** Handle of the open stick panel, so an interruption can clear its dim flag · 已打开面板的句柄，中断时用来清它的变淡标记 */
let hudStickHandle = null;
/** Write sequence: a slow earlier write must not overwrite what a later one already reported · 写入序号：先发后到的旧结果不能覆盖新结果 */
let hudWriteSeq = 0;

/**
 * Reflect the current position into the two number boxes on the settings page.
 *
 * <p>Only the input value is set: firing `input`/`change` would send the value straight back into a
 * second write and start a loop. A focused box is left alone — the user is typing in it.
 *
 * 把当前位置回写到设置页那两个数字框里。
 *
 * <p>只改 input 的 value：发 `input`/`change` 会把值再送进一次写入，形成回环。正在输入（有焦点）的框不动。
 */
function syncHudInputs(x, y) {
  const pairs = [['hudXPercent', x], ['hudYPercent', y]];
  for (const [key, value] of pairs) {
    // The boxes live in the plugin detail now; when that panel is closed there is nothing to mirror
    // into and the lookup simply finds nothing.
    // 这两个框现在在插件详情里；面板没开时没什么可回写的，查不到就是查不到。
    const input = document.querySelector('#pluginConfigBody .srow[data-key="' + key + '"] .num__input');
    // Compared before assigning: at an 8 ms write cadence most samples carry the same pair, and
    // touching the DOM for them would cost more than the write this function is serving.
    // 先比较再赋值：8ms 的写入节奏下多数采样是同一对数，为它们碰 DOM 比这次写入本身还贵。
    if (input && document.activeElement !== input && input.value !== String(value)) {
      input.value = String(value);
    }
  }
}

/**
 * Write the position, and tell the agent how long it should keep polling fast.
 *
 * <p>Both halves travel in one write on purpose: the agent reads the file once, sees the new numbers
 * and the lease together, and cannot end up fast-polling yesterday's position.
 *
 * 写位置，同时告诉 agent 这个快轮询节奏要维持到什么时候。
 *
 * <p>两件事必须一次写出去：agent 只读一次文件，数值和租约一起到手，就不会出现"读得很快但读到的是旧位置"。
 *
 * @param {number} leaseUntil epoch ms; 0 = back to the idle cadence · epoch 毫秒；0 = 回到空闲节奏
 */
async function writeHudPosition(x, y, leaseUntil) {
  const seq = ++hudWriteSeq;
  const target = state.settingsTarget || currentModTarget();
  syncHudInputs(x, y);
  if (state.settings && state.settings.mod && state.settings.mod.values) {
    state.settings.mod.values.hudXPercent = String(x);
    state.settings.mod.values.hudYPercent = String(y);
  }
  try {
    const result = await bridge.writeModSettings({
      hudXPercent: x,
      hudYPercent: y,
      hudStickUntil: leaseUntil
    }, target);
    if (seq !== hudWriteSeq) {
      return; // a newer write is still in flight, so this answer is stale · 后面还有更新的写入，这次结果作废
    }
    if (!result || !result.ok) {
      if (!hudStickErrorShown) {
        hudStickErrorShown = true;
        const reason = (result && result.error) || '';
        toast(refs.toasts, {
          level: 'error',
          text: t('toast.modWriteFailed') + (reason ? ' · ' + reason : '')
        });
      }
      return;
    }
    // The writer clamps and rounds, so take its answer as final — the box must show what is on disk
    // 写入端会夹紧并取整，所以以它回来的值为准——框里要显示磁盘上真正是什么
    if (result.values) {
      const diskX = result.values.hudXPercent;
      const diskY = result.values.hudYPercent;
      if (state.settings && state.settings.mod && state.settings.mod.values) {
        state.settings.mod.values.hudXPercent = diskX;
        state.settings.mod.values.hudYPercent = diskY;
      }
      // `values` is a string map; only feed the boxes when both halves parse
      // `values` 是字符串映射，两半都能解析才回填
      if (Number.isFinite(Number(diskX)) && Number.isFinite(Number(diskY))) {
        syncHudInputs(Number(diskX), Number(diskY));
      }
    }
  } catch (error) {
    if (!hudStickErrorShown) {
      hudStickErrorShown = true;
      toast(refs.toasts, {
        level: 'error',
        text: t('toast.modWriteFailed') + ' · ' + error.message
      });
    }
  }
}

/**
 * Queue a write from the stick, coalescing bursts.
 *
 * <p>Only the newest sample survives the wait, and a sample whose numbers are already on disk is
 * dropped outright unless the lease is due for a refresh — so the disk sees one write per *change*,
 * not one per tick.
 *
 * 摇杆每次变化都走这里，把连发合成一次写入。
 *
 * <p>等待期间只有最新的采样能活下来；如果这次采样的数字磁盘上已经是了，就直接丢掉，除非租约到了
 * 该续的时候——于是磁盘只按"变化"写入，而不是按 tick 写入。
 */
function queueHudStickWrite(x, y) {
  hudStickPending = { x, y };
  if (hudStickTimer) {
    return;
  }
  const wait = Math.max(0, HUD_STICK_INTERVAL - (Date.now() - hudStickSentAt));
  hudStickTimer = window.setTimeout(() => {
    hudStickTimer = 0;
    const next = hudStickPending;
    hudStickPending = null;
    if (!next) {
      return;
    }
    const now = Date.now();
    const same = next.x === hudStickLast.x && next.y === hudStickLast.y;
    if (same && now - hudStickLast.at < HUD_STICK_LEASE_REFRESH_MS) {
      // Nothing new to say and the lease is still young: skip the disk entirely
      // 没有新内容、租约又还没到期：完全不碰磁盘
      return;
    }
    hudStickSentAt = now;
    hudStickLast = { x: next.x, y: next.y, at: now };
    void writeHudPosition(next.x, next.y, now + HUD_STICK_LEASE_MS);
  }, wait);
}

/**
 * Tell the agent to poll fast until `until`, without touching the position.
 *
 * <p>Sent when the panel opens and when a gesture starts: it costs one small write and buys the agent
 * the time it needs (up to one idle tick) to be fast *before* the first pixel of movement.
 *
 * 只告诉 agent "到这一刻之前快读"，不动位置。
 *
 * <p>面板打开和手势开始时发一次：代价是一次很小的写入，换来的是"第一个像素移动之前"agent 已经快了。
 */
async function pushHudLease(until) {
  const target = state.settingsTarget || currentModTarget();
  try {
    await bridge.writeModSettings({ hudStickUntil: until }, target);
  } catch {
    // A failed lease only costs smoothness; the position writes will report the real problem.
    // 租约失败最多是这次拖动不顺；真正的问题会由位置写入报出来。
  }
}

/**
 * Announce that a gesture is about to start.
 *
 * 宣布一次手势即将开始。
 */
function beginHudStick() {
  void pushHudLease(Date.now() + HUD_STICK_PREWARM_MS);
}

/**
 * Pointer released (or a key was pressed): write the final position now and leave only a short lease,
 * so the agent applies the last value and drops back to 500 ms almost at once.
 *
 * 松手（或按了一次方向键）：立刻写入最终位置，只留一个很短的租约，
 * 让 agent 应用最后的值之后很快回到 500ms。
 */
function flushHudStickWrite(x, y) {
  if (hudStickTimer) {
    window.clearTimeout(hudStickTimer);
    hudStickTimer = 0;
  }
  hudStickPending = null;
  // Always written, even when the numbers did not move: the lease has to shrink to the tail value,
  // and that only happens on disk. Records the pair so the next drag can skip a redundant first write.
  // 即使数字没变也一定写：租约要缩到尾巴那个值，而那只有落盘才算数。记下这一对，
  // 下一次拖动就能省掉第一次冗余写入。
  hudStickSentAt = Date.now();
  hudStickLast = { x, y, at: hudStickSentAt };
  void writeHudPosition(x, y, Date.now() + HUD_STICK_TAIL_MS);
}

/**
 * Panel closing: write the final position and drop the lease outright.
 *
 * <p>Even when nothing moved, the lease has to be cleared — otherwise a panel opened and closed
 * without a drag would leave the agent at 20 Hz until the pre-warm expires.
 *
 * 面板关闭：写入最终位置并直接撤销租约。
 *
 * <p>即使一次都没拖动也要撤销——否则"打开又关掉"会让 agent 一直跑到预热带到期。
 */
function closeHudStick(x, y) {
  hudStickHandle = null;
  if (hudStickTimer) {
    window.clearTimeout(hudStickTimer);
    hudStickTimer = 0;
  }
  hudStickPending = null;
  hudStickSentAt = Date.now();
  hudStickLast = { x, y, at: hudStickSentAt };
  // The panel already restored the opacity on its way out; this is the belt to its braces. Closing
  // is the one path where a missed restore would outlive the gesture (the panel is gone, so nothing
  // else will ever send the stop edge), and `false` is idempotent in the main process.
  // 面板在退场时已经还原过透明度；这里是第二道保险。关闭是唯一一条"漏了还原就会比手势活得久"
  // 的路径（面板都没了，再没有别的东西会发结束边沿），而主进程里的 `false` 是幂等的。
  setWindowDimmed(false);
  void writeHudPosition(x, y, 0);
}

/**
 * Open the stick panel, seeded from the current values.
 *
 * 打开摇杆面板，以当前值为起点。
 */
function openHudPanel(trigger) {
  const values = (state.settings && state.settings.mod && state.settings.mod.values) || {};
  const x = Number(values.hudXPercent);
  const y = Number(values.hudYPercent);
  const scale = Number(values.hudScale);
  hudStickErrorShown = false;
  // A fresh gesture: clear the "already on disk" memo so the first sample of this drag always lands,
  // even if the panel happens to open at exactly the position written last time.
  // 新手势：清掉"磁盘上已经是这个值"的记录，让本次拖动的第一个采样一定落下——哪怕面板正好开在
  // 上次写过的那个位置上。
  hudStickLast = { x: NaN, y: NaN, at: 0 };
  hudStickHandle = openHudJoystick({
    x: Number.isFinite(x) ? x : 1.6,
    y: Number.isFinite(y) ? y : 2.8,
    scale: Number.isFinite(scale) ? scale : 1,
    onStart: beginHudStick,
    onMove: queueHudStickWrite,
    onCommit: flushHudStickWrite,
    onDimChange: setWindowDimmed,
    onClose: closeHudStick,
    trigger
  });
  // Pre-warm: the agent needs up to one idle tick to notice, and that tick should pass while the
  // hand is still moving towards the stick.
  // 预热：agent 最多要一个空闲周期才发现，这个周期应该花在手还没摸到摇杆的时候。
  beginHudStick();
}

/**
 * Turn the window into a sheet of glass while the stick is being moved, and put it back on release.
 *
 * <p>Why: the launcher sits on top of the game, so while dragging, the window covers the HUD that is
 * supposed to be following the stick. The window's own surface goes transparent (main process) and
 * the page's shell steps aside (`.is-glass`) so the panel is the only thing left on screen — the game
 * and its HUD stay visible around it.
 *
 * <p>Two halves, both edge-triggered: the class is what the stylesheet can see, the IPC is what the
 * window manager can see. Either failing alone leaves a readable panel, so both are swallowed.
 *
 * 拖动摇杆时把窗口变成一片玻璃，松手还原。
 *
 * <p>为什么：启动器压在游戏上，拖动期间正好挡住那个本该跟着摇杆走的 HUD。窗口自己的表面变透明（主进程
 * 那边做），页面外壳同时让开（`.is-glass`），屏幕上就只剩那个面板——游戏和它的 HUD 在四周照旧可见。
 *
 * <p>两半都是边沿触发：类是样式表能看见的，IPC 是窗口管理器能看见的。任一半失败都还留着一个能读的面板，
 * 所以两处都吞掉异常。
 *
 * @param {boolean} dim
 */
function setWindowDimmed(dim) {
  const glass = dim === true;
  document.documentElement.classList.toggle('is-glass', glass);
  if (!bridge || typeof bridge.windowOpacity !== 'function') {
    return;
  }
  void bridge.windowOpacity(glass).catch(() => {
    // Cosmetic only: a rejected call means the panel keeps whatever surface it has, which is exactly
    // the state the feature is supposed to leave behind anyway.
    // 纯装饰：调用被拒就是面板保持当前表面，而"保持原样"本来就是这功能该留下的状态。

  });
}

async function relocateModConfig(options = {}) {
  const quiet = options.quiet === true;
  const target = currentModTarget();
  try {
    const result = await bridge.relocateModConfig(target);
    if (state.settings && state.settings.mod) {
      state.settings.mod.path = result.path;
      state.settings.mod.exists = result.exists;
      state.settingsTarget = target;
      if (result.values) {
        state.settings.mod.values = result.values;
      }
      if (state.view === 'settings') {
        paintSettings();
      }
    }
    if (quiet) {
      return;
    }
    if (result.path) {
      toast(refs.toasts, { level: 'success', text: t('toast.modWriteOk', result.path) });
    } else {
      toast(refs.toasts, { level: 'error', text: t('toast.relocateNoPath') });
    }
  } catch (error) {
    if (!quiet) {
      toast(refs.toasts, { level: 'error', text: t('toast.relocateFailed', error.message) });
    }
  }
}

/* ── Auto scan / auto inject · 自动扫描 / 自动注入 ───────── */

/**
 * Adaptive polling interval.
 *
 * The injector keeps scanning from launch and ignores whether it is in the foreground (auto inject must finish the job in the background):
 *   empty field probes every 3 seconds (waiting for the client to be started),
 *   once a process is found it slows to 15 seconds (already found, no point pulling PowerShell every 3 seconds),
 *   when all processes are gone it returns to 3 seconds.
 *
 * 自适应轮询间隔。
 *
 * 注入器一启动就一直扫，不看在不在前台（自动注入要能在后台把活干完）：
 *   空场子 3 秒一探（等人把客户端开起来），
 *   一旦扫到进程就放慢到 15 秒（已经找到了，没必要每 3 秒拉一次 PowerShell），
 *   进程全没了再回到 3 秒。
 */
const SCAN_FAST_MS = 3000;
const SCAN_SLOW_MS = 15000;

let scanTimer = null;
let scanInterval = SCAN_FAST_MS;
/**
 * Auto injection currently counting down: { pid, deadline, timer }
 *
 * 正在倒计时的自动注入：{ pid, deadline, timer }
 */
let pendingInject = null;

function scheduleNextScan(delay = scanInterval) {
  if (scanTimer) {
    clearTimeout(scanTimer);
  }
  scanTimer = setTimeout(runScan, Math.max(200, delay));
}

async function runScan() {
  scanTimer = null;
  // While injecting, the service returns an empty array (busy); do not use that result to decide "is there a process"
  // 注入过程中 service 会直接返回空数组（busy），别拿这个结果去判"有没有进程"
  if (state.scene === 'injecting') {
    scheduleNextScan();
    return;
  }
  const started = Date.now();
  let found = state.targets.length > 0;
  try {
    const targets = await bridge.listTargets({ silent: true });
    if (Array.isArray(targets)) {
      found = targets.length > 0;
    }
  } catch {
    // If the scan fails, keep the current cadence and try again next time
    // 扫描失败就维持当前节奏，下一次再试
  }
  const next = found ? SCAN_SLOW_MS : SCAN_FAST_MS;
  if (next !== scanInterval) {
    scanInterval = next;
    // The main process forwards this line to stdout, so the cadence switch is visible when self-checking
    // 主进程会把这一行转到 stdout，自检时能直接看到节奏切换
    console.info('[scan] targets=' + (found ? 'yes' : 'no') + ' interval=' + scanInterval + 'ms');
  }
  // Subtract the time this scan itself took (starting PowerShell on Windows takes about 1 second);
  // otherwise the 3-second cadence actually becomes a bit more than 4 seconds
  // 扣掉这次扫描本身花的时间（Windows 起一次 PowerShell 约 1 秒），
  // 否则 3 秒的节奏实际会变成 4 秒多
  scheduleNextScan(scanInterval - (Date.now() - started));
}

function startAutoScan() {
  if (scanTimer) {
    return;
  }
  scanInterval = state.targets.length > 0 ? SCAN_SLOW_MS : SCAN_FAST_MS;
  scheduleNextScan();
}

function stopAutoScan() {
  if (scanTimer) {
    clearTimeout(scanTimer);
    scanTimer = null;
  }
}

/**
 * The inject button's label during the countdown goes through here; on cancel it is handed back to render.renderPrimary.
 *
 * 注入按钮在倒计时期间的文案走这里；取消时再交回 render.renderPrimary。
 */
function paintAutoInject(target, secondsLeft) {
  refs.btnInject.disabled = false;
  refs.btnLabel.textContent = t('btn.countdown', secondsLeft);
  refs.btnInject.classList.add('is-auto');
  refs.tip.textContent = t('tip.detected', target.client, target.pid, secondsLeft);
}

function cancelAutoInject() {
  if (pendingInject) {
    clearInterval(pendingInject.timer);
    pendingInject = null;
  }
  if (!refs.btnInject.classList.contains('is-auto')) {
    return;
  }
  refs.btnInject.classList.remove('is-auto');
  const selected = state.targets.find((item) => item.pid === state.selectedPid);
  render.renderPrimary(refs.btnInject, refs.btnLabel, {
    scene: state.scene,
    hasTarget: Boolean(selected && selected.injectable)
  });
  paintTip(state.scene);
}

function scheduleAutoInject(target, seconds) {
  cancelAutoInject();
  const deadline = Date.now() + seconds * 1000;
  const tick = () => {
    if (!pendingInject) {
      return;
    }
    const left = Math.max(0, Math.ceil((pendingInject.deadline - Date.now()) / 1000));
    paintAutoInject(target, left);
    if (left <= 0) {
      const pid = pendingInject.pid;
      cancelAutoInject();
      void injectByPid(pid);
    }
  };
  pendingInject = { pid: target.pid, deadline, timer: setInterval(tick, 250) };
  paintAutoInject(target, seconds);
}

/**
 * After every new process list, decide: start / keep / cancel the countdown.
 *
 * 每次拿到新进程列表后判断：要不要开始 / 维持 / 取消倒计时。
 */
function maybeScheduleAutoInject() {
  const option = state.settings && state.settings.injector;
  if (!option || option.autoInject !== true) {
    cancelAutoInject();
    return;
  }
  if (state.scene === 'injecting' || state.scene === 'attached') {
    cancelAutoInject();
    return;
  }
  const candidates = state.targets.filter((item) => item.injectable
    && item.pid !== state.injectedPid
    && item.pid !== state.failedPid);
  if (!candidates.length) {
    cancelAutoInject();
    return;
  }
  const preferred = candidates.find((item) => item.pid === state.selectedPid) || candidates[0];
  if (pendingInject && pendingInject.pid === preferred.pid) {
    return; // same target keeps counting down; do not restart the timer every 3 seconds · 同一个目标继续倒计时，别每 3 秒重新计时
  }
  scheduleAutoInject(preferred, Math.max(1, Number(option.autoInjectDelaySec) || 5));
}

async function injectByPid(pid) {
  state.selectedPid = pid;
  state.attemptPid = pid;
  paintTargets();
  await bridge.inject(pid);
}

async function startInject() {
  // Clicking the button while counting down = cancel, not inject immediately
  // 正在倒计时的时候点按钮 = 取消，不是立刻注入
  if (pendingInject) {
    cancelAutoInject();
    toast(refs.toasts, { level: 'info', text: t('toast.autoCancelled') });
    return;
  }
  const target = state.targets.find((t) => t.pid === state.selectedPid);
  if (!target) {
    toast(refs.toasts, { level: 'info', text: t('toast.pickTargetFirst') });
    return;
  }
  if (!target.injectable) {
    toast(refs.toasts, { level: 'error', text: t('toast.targetUnverified', target.client) });
    return;
  }
  motion.pulse(refs.btnInject, 'is-pressed', 220);
  state.attemptPid = target.pid;
  await bridge.inject(target.pid);
}

function bindChrome() {
  refs.btnMinimize.addEventListener('click', () => bridge.window('minimize'));
  refs.btnClose.addEventListener('click', () => bridge.window('close'));
  refs.btnMaximize.addEventListener('click', () => bridge.window('maximize'));
  // A maximised window sits flush with the screen, so the rounded corner has to go flat or the
  // desktop shows through it. The state comes from the main process because CSS cannot see it.
  // 最大化后窗口贴着屏幕边，圆角必须归零，否则四角会露出桌面。状态由主进程给，CSS 看不到。
  window.bridge.onWindowState((maximized) => {
    document.documentElement.dataset.maximized = maximized ? '1' : '0';
    const key = maximized ? 'win.restore' : 'win.maximize';
    refs.btnMaximize.dataset.i18nTitle = key;
    refs.btnMaximize.dataset.i18nAria = key;
    refs.btnMaximize.title = t(key);
    refs.btnMaximize.setAttribute('aria-label', t(key));
  });
  // The main process restored the opacity on its own (window minimized/hidden/deactivated
  // mid-drag). It already did the work; all that is left is to drop the panel's own flag, or the
  // next drag would think it is still dimmed and never send a fresh start edge.
  // 主进程自己还原了透明度（拖到一半窗口被最小化/隐藏/失去激活）。活已经干完了，剩下只需清掉
  // 面板本地的标记，否则下一次拖动会以为自己还在变淡，永远不发新的开始边沿。
  window.bridge.onWindowOpacityReset(() => {
    if (hudStickHandle && typeof hudStickHandle.syncUndimmed === 'function') {
      hudStickHandle.syncUndimmed();
    }
  });
  refs.btnTheme.addEventListener('click', () => {
    void cycleTheme();
  });
  refs.btnTheme.addEventListener('pointerdown', (event) => motion.ripple(event, refs.btnTheme, 'dark'));
  // Primary button glow follows the pointer (the MCHOSE-style effect)
  // 主按钮的光斑跟随指针（MCHOSE 那套光效）
  motion.trackGlow(refs.btnInject);
  refs.btnRefresh.addEventListener('click', (event) => {
    motion.ripple(event, refs.btnRefresh, 'dark');
    void refresh();
  });
  refs.btnInject.addEventListener('click', (event) => {
    motion.ripple(event, refs.btnInject, 'light');
    void startInject();
  });
  refs.btnClearLog.addEventListener('click', () => {
    state.log = [];
    render.renderLog(refs.logBody, []);
  });
  refs.btnPluginImport.addEventListener('click', () => {
    void importPlugin();
  });
  refs.btnPluginFolder.addEventListener('click', () => {
    bridge.openPluginFolder();
  });
  refs.btnPluginStore.addEventListener('click', () => openStore());
  refs.btnStoreBack.addEventListener('click', () => switchView('plugins'));
  refs.btnStoreRefresh.addEventListener('click', () => {
    void loadStore(true);
  });

  installDragHandlers();
  refs.btnExportLog.addEventListener('click', async () => {
    refs.btnExportLog.disabled = true;
    const label = refs.btnExportLog.textContent;
    refs.btnExportLog.textContent = t('log.exporting');
    try {
      const result = await bridge.exportLogs();
      if (result.ok) {
        toast(refs.toasts, { level: 'success', text: t('log.exported', result.file) });
      } else if (!result.canceled) {
        toast(refs.toasts, { level: 'error', text: t('log.exportFailed', result.error || '') });
      }
    } catch (error) {
      toast(refs.toasts, { level: 'error', text: t('log.exportFailed', error.message) });
    } finally {
      refs.btnExportLog.textContent = label;
      refs.btnExportLog.disabled = false;
    }
  });

  for (const item of refs.segments) {
    item.addEventListener('click', (event) => {
      motion.ripple(event, item, 'dark');
      switchView(item.dataset.view);
    });
  }

  document.addEventListener('keydown', (event) => {
    // When focus is in an input, all shortcuts yield to typing — the settings page has numeric/text inputs,
    // and previously pressing 1/2/3 switched pages outright, making it impossible to type numbers.
    // 焦点在输入框里时，所有快捷键都让位给打字——设置页有数字/文本输入，
    // 之前按 1/2/3 会直接切页，根本没法输入数字。
    const target = event.target;
    const typing = target instanceof HTMLElement
      && (target.tagName === 'INPUT' || target.tagName === 'SELECT' || target.tagName === 'TEXTAREA'
        || target.isContentEditable);
    if (typing) {
      return;
    }
    if (event.key === 'Enter' && !refs.btnInject.disabled) {
      void startInject();
    } else if (event.key === 'F5' || event.key.toLowerCase() === 'r') {
      event.preventDefault();
      void refresh();
    }
  });

  window.addEventListener('resize', () => {
    const active = refs.segments.find((item) => item.classList.contains('is-active'));
    motion.slideIndicator(refs.segmentTrack, active);
  });
}

/* ── Startup · 启动 ──────────────────────────────────────── */

/** The tour is started at most once per page load. · 引导每次页面加载最多启动一次。 */
let onboardingStarted = false;

/**
 * Start the first-run tour if this install has not seen it.
 *
 * <p>Called twice on purpose: once with a cheap probe right after the language is up (so the
 * overlay is on screen before any slow work paints a half-built launcher behind it), and once at
 * the end of boot with the settings that startup already fetched (the fallback for a probe that
 * failed). `onboardingStarted` makes the second call a no-op when the first one worked.
 *
 * 如果这台机器还没走过，就启动首次引导。
 *
 * <p>刻意调用两次：一次在语言就绪后用一个便宜的探测（这样遮罩在任何耗时工作把半成品界面画出来
 * 之前就已经盖上去），一次在 boot 末尾用启动流程本来就取回的设置（探测失败时的兜底）。
 * `onboardingStarted` 让第二次在第一次成功时什么也不做。
 *
 * @param {{injector?: {onboardingDone?: boolean}}|null} settings
 */
function maybeStartOnboarding(settings) {
  if (onboardingStarted) {
    return;
  }
  if (!settings || !settings.injector || settings.injector.onboardingDone === true) {
    return;
  }
  onboardingStarted = true;
  // Closed before the overlay paints, not after: the tour is about to cover the only page that can
  // install a plugin.
  // 在遮罩画出来之前就关掉，而不是之后：引导即将盖住唯一能安装插件的那个页面。
  setDragDropEnabled(false);
  startOnboarding({
    root: refs.onboard,
    stage: refs.onboardStage,
    dots: refs.onboardDots,
    back: refs.onboardBack,
    next: refs.onboardNext,
    nextLabel: refs.onboardNextLabel,
    skip: refs.onboardSkip
  }, {
    // What the settings step shows as its starting point. The tour never re-reads the file: it is
    // the single writer for the duration, and a value that changed underneath it would only confuse
    // the highlight.
    // 设置步骤显示成什么样子从这儿开始。引导期间它不再读文件：这段时间里它是唯一的写入者，底下变了的
    // 值只会让高亮错位。
    settings: settings.injector,
    themeMode: theme.mode,
    onDone: async () => {
      // Reopened first and unconditionally: finishing and skipping both mean the launcher is the
      // user's again, and a failed settings write must not leave drag-and-drop dead until restart.
      // 先无条件打开：完成和跳过都意味着启动器回到用户手上，一次写设置失败不能让拖拽导入死到下次启动。
      setDragDropEnabled(true);
      await saveAppSetting({ onboardingDone: true });
      // The launch's automatic check was skipped while the tour owned the window; this is that
      // check arriving late rather than never.
      // 这次启动的自动检查在引导占着窗口时被跳过了；这里让它晚到，而不是不到。
      maybeAutoUpdateCheck();
    },
    onLanguage: async (code) => {
      // Persisted first: if the write fails the tour keeps the old language instead of showing a
      // translation the next launch will not remember.
      // 先落盘：写失败时引导保持旧语言，而不是显示一个下次启动就不认账的翻译。
      await saveAppSetting({ appLanguage: code });
    },
    repaintPage: () => {
      // `applyStatic` covers every `data-i18n` node; the header and the credits are the two places
      // that are painted by hand.
      // `applyStatic` 覆盖所有 `data-i18n` 节点；页头和鸣谢是两处手工绘制的地方。
      applyStatic();
      paintHeader(state.view);
      renderAbout();
    },
    setTheme: async (mode) => {
      theme.set(mode);
      paintThemeButton();
      try {
        const result = await bridge.setTheme(mode);
        theme.sync(result && result.resolved);
      } catch (error) {
        toast(refs.toasts, { level: 'error', text: t('toast.themeSaveFailed', error.message) });
      }
    },
    saveSettings: async (patch) => {
      await saveAppSetting(patch);
    },
    reschedule: () => {
      // Auto-inject just became reachable (or its wait time moved): the countdown has to be rebuilt
      // from the new value now, not on the next launch.
      // 自动注入刚变得可用（或等待时长变了）：倒计时必须按新值重排，而不是等下次启动。
      maybeScheduleAutoInject();
    },
    confirmSkip: () =>
      openModal({
        title: t('onboard.skipConfirmTitle'),
        body: t('onboard.skipConfirmBody'),
        okText: t('onboard.skipConfirmOk'),
        cancelText: t('onboard.skipConfirmCancel'),
        tone: 'danger'
      })
  });
}

async function boot() {
  // Language first: every string below (including error toasts) goes through t()
  // 语言先就位：下面所有文案（包括错误 toast）都走 t()
  await initI18n();
  applyStatic();
  // The about page text is hardcoded; applyStatic will not touch it, so refresh it once here
  // 关于页的文案是硬编码的，applyStatic 不会碰它，得自己刷一次
  renderAbout();
  // Before the slow half of startup: the window is already on screen by now, and a tour that
  // arrives after the device scan would first show the user a half-painted launcher.
  // 放在启动中较慢的那一半之前：此刻窗口已经在屏幕上了，晚到的引导会先让用户看到一个画了一半的界面。
  try {
    maybeStartOnboarding(await bridge.readSettings({}));
  } catch {
    // The probe is an optimisation, not a requirement: boot's tail tries again with the settings it
    // fetches anyway.
    // 这次探测是优化，不是必需：boot 末尾会拿它本来就要取的设置再试一次。
  }
  bindChrome();
  bridge.onEvent(handleEvent);
  bridge.update.onAvailable((update) => showUpdate(update));
  refs.updCancel.addEventListener('click', () => {
    if (!updateBusy) {
      closeUpdate();
    }
  });
  refs.updGo.addEventListener('click', () => {
    void startUpdate();
  });
  // Closing via ESC must also reset, otherwise the next open carries the previous probe results and selected route
  // ESC 关窗也走一遍复位，否则下次打开会带着上一次的测速结果和选中线路
  refs.updDialog.addEventListener('close', () => {
    if (!updateBusy) {
      resetMirrorPanel();
    }
  });
  refs.modalCancel.addEventListener('click', () => closeModal(false));
  refs.modalOk.addEventListener('click', () => closeModal(true));
  refs.modalScrim.addEventListener('click', () => closeModal(false));
  motion.mount();

  try {
    const info = await bridge.info();
    // Theme follows the main process (it reads the last persisted choice); if unavailable, stay on "auto"
    // 主题以主进程为准（它读的是上次落盘的选择）；拿不到就维持"自动"
    if (info.theme) {
      theme.set(info.theme.mode);
      theme.sync(info.theme.resolved);
    }
    paintThemeButton();
    if (!info.dev && !info.injectorReady) {
      toast(refs.toasts, {
        level: 'error',
        text: t('toast.noInjector')
      });
    } else if (info.service && (info.service.state === 'denied' || info.service.state === 'error')) {
      // The resident injector could not be started. Worth a toast of its own: the file is there, the
      // problem is permission or a crash, and the sentence has to say which.
      // 常驻注入器没能起来。值得单独一条提示：文件是好的，问题在权限或崩溃，文案要说清是哪一种。
      toast(refs.toasts, {
        level: 'error',
        text: t(info.service.state === 'denied' ? 'err.serveDenied' : 'err.serveDown')
      });
    }
  } catch (error) {
    toast(refs.toasts, { level: 'error', text: t('toast.mainSilent', error.message) });
  }

  await refresh();

  // Fetch settings once up front: injector settings like the log line cap must take effect at startup,
  // not wait until the user opens the settings page
  // 先拉一次设置：日志行数上限这类注入器设置启动就要生效，不能等用户点开设置页
  const snapshot = await loadSettings();
  if (snapshot) {
    state.version = snapshot.injector && snapshot.injector.version;
  }

  const initialView = location.hash.replace('#', '');
  if (initialView === 'log' || initialView === 'plugins' || initialView === 'settings' || initialView === 'about'
    || initialView === 'replays' || initialView === 'islands') {
    switchView(initialView);
  } else if (initialView === 'store') {
    // A reload lands here after a language switch. The page is cheap to rebuild from a fresh fetch,
    // and re-opening it that way keeps one code path for "the store is on screen".
    // 换语言后整页重载会落在这里。从一次新的抓取重建这一页很便宜，这么回来也让"商店在屏幕上"只有
    // 一条代码路径。
    openStore();
  } else if (initialView === 'plugin-detail') {
    // The page is per-plugin, and which one is only known after the store is read — fall back to the
    // grid when that turns up empty instead of showing an empty settings page
    // 这一页属于某个具体插件，而读到插件库才知道是哪个——读出来是空就退回网格，而不是显示一个空设置页
    await loadPlugins();
    if (state.plugins.length) {
      state.selectedPlugin = state.selectedPlugin || state.plugins[0].id;
      switchView('plugin-detail');
    } else {
      switchView('plugins');
    }
  }

  requestAnimationFrame(() => {
    const active = refs.segments.find((item) => item.classList.contains('is-active'));
    motion.slideIndicator(refs.segmentTrack, active);
  });

  // Scan from launch on: ignore whether it is in the foreground, auto inject must be able to finish in the background
  // 启动就一直扫：不看在不在前台，自动注入要能在后台跑完
  startAutoScan();
  maybeScheduleAutoInject();

  // First run, second chance: the early probe may have failed. By now the settings are in hand, and
  // `maybeStartOnboarding` ignores this call if the tour is already up.
  // 首次使用，第二次机会：早先那次探测可能失败。此刻设置已经在手上，而引导若已启动，这个调用会被忽略。
  maybeStartOnboarding(snapshot);
  maybeAutoUpdateCheck();
}

void boot();
