/**
 * Drag-and-drop installer state machine.
 *
 * <p>Kept out of `app.js` and free of DOM access on purpose: the interesting part is not
 * "listen for drop", it is what happens when the pointer wobbles across an edge, when the user picks
 * another tab mid-drag, when they leave the window, or when a second file arrives while the first is
 * still installing. That is a state machine, and a state machine can be exercised without a real
 * mouse — which is the only way any of these branches ever get tested.
 *
 * <p>Every capability it needs is injected (`deps`), so the same controller runs against the real
 * window in production and against a few fake objects in a script.
 *
 * 拖拽安装状态机。
 *
 * <p>故意放在 `app.js` 外面、也不碰 DOM：真正有意思的不是"监听 drop"，而是指针擦着边缘抖、
 * 用户在拖拽途中换了标签页、拖出了窗口、或者第一个还在装时又来一个文件——这些情况下会发生什么。
 * 那是一台状态机，而状态机不需要真鼠标就能跑，这也是上面那些分支唯一可能被测到的方式。
 *
 * <p>它需要的每一项能力都是注入进来的（`deps`），所以同一个 controller 在生产里对着真窗口跑，
 * 在脚本里对着几个假对象跑。
 */

/**
 * @param {object} deps
 * @param {(event:any)=>boolean} deps.hasFiles      does this drag carry files · 这次拖拽带的是不是文件
 * @param {()=>string} deps.currentView             current view id · 当前页面 id
 * @param {(view:string)=>void} deps.switchView     change page · 切页
 * @param {()=>void} deps.showHint                  show the drop target · 显示投放区
 * @param {()=>void} deps.hideHint                  hide the drop target · 隐藏投放区
 * @param {(file:any)=>string} deps.pathForFile     real path of a dropped file · 拖进来的文件的真实路径
 * @param {(path:string)=>void} deps.importFile     start the install · 开始安装
 * @param {(file:any)=>string} [deps.fileKind]      'plugin' | 'replay' | 'island' | '' for a dropped file
 *                                                 这次拖进来的文件属于哪一类
 * @param {(text:string)=>void} deps.notify         one-line message · 一行提示
 * @param {()=>void} [deps.raiseWindow]             bring the window to the front once · 把窗口提到最前一次
 * @param {number} [deps.leaveDelay]                edge-wobble grace, ms · 边缘抖动的宽限，毫秒
 * @param {number} [deps.staleAfter]                silence after which a stuck drag is written off, ms
 *                                                  多久没有事件就把卡住的拖拽当作已结束，毫秒
 */
export function createDragController(deps) {
  const {
    hasFiles,
    currentView,
    switchView,
    showHint,
    hideHint,
    pathForFile,
    importFile,
    fileKind,
    notify,
    raiseWindow,
    leaveDelay = 90,
    staleAfter = 800
  } = deps;

  const state = {
    active: false,
    depth: 0,
    /** Where the drag started; where leaving the window returns to. · 拖拽起点；拖出窗口回到这里。 */
    returnView: 'devices',
    /** True while the controller itself is changing pages. · controller 自己切页时为 true。 */
    switching: false
  };

  let leaveTimer = 0;
  let lastAt = 0;

  /**
   * Write off a drag that never reported an end.
   *
   * <p>Not every way a drag dies produces an event: pressing Esc, the source application crashing,
   * or a window losing the drag all leave the operation silently finished. If the state stayed
   * `active`, every later drag would only bump the counter and the launcher would stop switching
   * pages — the feature would look broken until restart. Silence is the signal.
   *
   * 把一次没有报告结束的拖拽当作已结束。
   *
   * <p>不是每种拖拽都会以事件收场：按 Esc、来源程序崩了、窗口丢了拖拽——都可能是无声结束。如果
   * 状态一直挂着 `active`，之后每次拖入都只是把计数器加一，启动器再也不会切页——这个功能会显得
   * 坏掉，直到重启。沉默本身就是信号。
   */
  function dropStale(now) {
    if (state.active && lastAt && now - lastAt > staleAfter) {
      state.active = false;
      state.depth = 0;
      clearLeave();
    }
  }

  function clearLeave() {
    if (leaveTimer) {
      clearTimeout(leaveTimer);
      leaveTimer = 0;
    }
  }

  /**
   * End the drag.
   *
   * @param {boolean} restore go back to the page the drag began on
   */
  function end(restore) {
    clearLeave();
    const wasActive = state.active;
    state.active = false;
    state.depth = 0;
    hideHint();
    if (!wasActive || !restore) {
      return;
    }
    const back = state.returnView;
    if (back && back !== currentView()) {
      state.switching = true;
      switchView(back);
      state.switching = false;
    }
  }

  /**
   * Tell the controller the user changed page on their own.
   *
   * <p>Only a move *off* the plugins tab rewrites the return target: the user has decided they are
   * not dropping here, and if the drag then leaves the window it should put them where they chose to
   * be. Moving *back* to the plugins tab keeps the original target, so a drag that ends outside the
   * window still returns to where it started.
   *
   * 告诉 controller：用户自己换页了。
   *
   * <p>只有**离开**插件页才改写回归目标：用户已经表示不打算在这里放，之后拖出窗口就该把他放到
   * 他自己选的地方。**切回**插件页则保留原目标，所以最终在窗口外结束的拖拽仍然回到起点。
   */
  function noteUserNavigation(view) {
    if (!state.active || state.switching) {
      return;
    }
    if (view !== 'plugins') {
      state.returnView = view;
    }
  }

  function onDragEnter(event) {
    if (!hasFiles(event)) {
      return false;
    }
    const now = Date.now();
    dropStale(now);
    lastAt = now;
    clearLeave();
    state.depth += 1;
    if (state.active) {
      return true;
    }
    state.active = true;
    state.returnView = currentView();
    // One raise, before the page switches, and no lasting state: the window has to be visible to be
    // a drop target, and the switch is a repaint of a window the user may not be able to see — but
    // staying above everything would also cover the window the file is being dragged out of.
    // 抬一次，在切页之前，不留任何状态：窗口得看得见才可能被投放，而切页正是给一个用户可能根本看不见的
    // 窗口重绘——但一直压在所有窗口之上，又会挡住文件正被拖出来的那个窗口。
    if (raiseWindow) {
      raiseWindow();
    }
    showHint();
    // The drop target (and its "release to install" plate) only exists on the plugins page, so a
    // drag that starts anywhere else is moved there before the button is released. The two media
    // pages are exempt: a replay dropped while looking at the replay list must not jump to a page
    // that has nothing to do with it.
    // 投放区（连同"松开即可安装"那块牌子）只存在于插件页，所以在别处开始的拖拽会在松手之前把窗口切到
    // 那里。两个媒体页例外：正在看回放列表时拖进一个回放，不该跳到跟它无关的那一页去。
    if (currentView() !== 'plugins' && currentView() !== 'replays' && currentView() !== 'islands') {
      // Switch before the button is released, not after: the drop target has to be on screen while
      // the user is still deciding where to let go
      // 在松手之前切页，而不是之后：用户还在决定往哪儿放的时候，投放区就得已经在屏幕上
      state.switching = true;
      switchView('plugins');
      state.switching = false;
    }
    return true;
  }

  function onDragOver(event) {
    // Only `dragenter` decides whether this drag is ours. By the time dragover/dragleave arrive the
    // dataTransfer can already be empty — Chromium drops the payload as soon as the operation is
    // cancelled — and re-checking `hasFiles` here would ignore the very event that ends the drag.
    // 只有 `dragenter` 负责判断这次拖拽是不是我们的。到 dragover/dragleave 时 dataTransfer 可能
    // 已经是空的——操作一旦取消，Chromium 就把载荷清了——在这里再查 `hasFiles` 会漏掉正是用来
    // 结束拖拽的那个事件。
    if (!state.active) {
      return false;
    }
    lastAt = Date.now();
    return true;
  }

  function onDragLeave(event) {
    if (!state.active) {
      return false;
    }
    lastAt = Date.now();
    state.depth -= 1;
    if (state.depth > 0) {
      return true;
    }
    // dragenter/dragleave are not perfectly paired at this speed: brushing an edge can drop the
    // counter to zero for a frame while the file is still inside. Confirm before undoing the page
    // change — a flicker of the wrong page is worse than a 90 ms delay.
    // 这个速度下 dragenter/dragleave 并不严格成对：擦着边缘走时计数器会有一帧归零，而文件还在窗口里。
    // 撤掉切页之前先确认——错闪一下页面比晚 90ms 更糟。
    clearLeave();
    leaveTimer = setTimeout(() => {
      leaveTimer = 0;
      if (state.active && state.depth <= 0) {
        end(true);
      }
    }, leaveDelay);
    return true;
  }

  function onDrop(event) {
    if (!state.active) {
      return false;
    }
    const files = Array.from((event && event.dataTransfer && event.dataTransfer.files) || []);
    end(false);
    if (!files.length) {
      return true;
    }
    const kind = fileKind ? fileKind(files[0]) : 'plugin';
    const home = kind === 'replay' ? 'replays' : kind === 'island' ? 'islands' : 'plugins';
    // The file lands on its own page, whichever page the drag started on. A replay released over
    // the device list therefore imports into the replay folder and shows it, instead of being
    // judged by whichever page happened to be on screen — the file already says what it is.
    // 文件落在它自己那一页，不管这次拖拽是从哪一页开始的。在设备列表上松手放下的回放，会导入回放目录
    // 并把它显示出来，而不是由"当时屏幕上碰巧是哪一页"来决定——文件本身已经说明了自己是什么。
    if (currentView() !== home) {
      state.switching = true;
      switchView(home);
      state.switching = false;
    }
    if (files.length > 1) {
      notify('multiple');
    }
    const filePath = pathForFile(files[0]);
    if (!filePath) {
      notify('no-path');
      return true;
    }
    importFile(filePath);
    return true;
  }

  return { state, onDragEnter, onDragOver, onDragLeave, onDrop, end, noteUserNavigation };
}
