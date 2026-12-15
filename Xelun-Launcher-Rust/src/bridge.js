/*
 * The `window.bridge` object the renderer already expects, rebuilt on top of WebView2's IPC.
 *
 * The renderer was written against a preload script that exposed exactly this object, and it is not
 * touched by the Rust port: this file recreates the same surface with the same argument order, the
 * same promise shapes and the same unsubscribe convention. If a method here is missing or returns a
 * different shape, the page shows a symptom — a dead button, a `[object Object]` label — rather than
 * an error, so the contract is copied method by method from the old preload.
 *
 * 渲染层已经在用的 `window.bridge`，用 WebView2 的 IPC 重建。
 *
 * 渲染层是针对一个暴露这份对象的预加载脚本写的，Rust 移植没有动它：本文件用相同的参数顺序、
 * 相同的 Promise 形状、相同的退订约定重建同一个表面。这里少一个方法或形状不对，页面表现的是
 * 症状（按不动的按钮、`[object Object]` 标签）而不是报错，所以契约是照旧 preload 逐方法抄的。
 */

(function () {
  'use strict';

  var pending = new Map();
  var seq = 0;
  var handlers = new Map();

  function send(channel, args) {
    return new Promise(function (resolve) {
      var id = ++seq;
      pending.set(id, resolve);
      try {
        window.ipc.postMessage(JSON.stringify({ id: id, channel: channel, args: args || [] }));
      } catch (error) {
        pending.delete(id);
        resolve({ ok: false, error: String(error) });
      }
    });
  }

  /* Called by the host once per answered request. `payload` is already a JSON string so the host
     does not have to escape it into a JavaScript literal. */
  /* 每个请求被回答后由宿主调用。`payload` 已经是 JSON 字符串，宿主不必把它转义进 JS 字面量。 */
  window.__bt_reply = function (id, payload) {
    var resolve = pending.get(id);
    if (!resolve) {
      return;
    }
    pending.delete(id);
    resolve(decode(payload));
  };

  /* One push from the host: dispatch to every subscriber of that channel. */
  /* 宿主推来一条消息：分发给该通道的所有订阅者。 */
  window.__bt_emit = function (channel, payload) {
    var set = handlers.get(channel);
    if (!set) {
      return;
    }
    var value = decode(payload);
    set.forEach(function (handler) {
      try {
        handler(value);
      } catch (error) {
        console.error('[bridge] handler threw on ' + channel, error);
      }
    });
  };

  /* The host evaluates `__bt_reply(id, <json>)`, so the payload arrives as a live object; older
     call sites passed a JSON string. Accept both instead of choosing one and breaking the other. */
  /* 宿主求值的是 `__bt_reply(id, <json>)`，载荷到手时已经是对象；早期调用点传的是字符串。
     两种都接受，而不是挑一种把另一种弄坏。 */
  function decode(payload) {
    if (payload === '' || payload === null || payload === undefined) {
      return null;
    }
    if (typeof payload !== 'string') {
      return payload;
    }
    try {
      return JSON.parse(payload);
    } catch (error) {
      return null;
    }
  }

  function on(channel, handler) {
    if (typeof handler !== 'function') {
      return function () {};
    }
    var set = handlers.get(channel);
    if (!set) {
      set = new Set();
      handlers.set(channel, set);
    }
    set.add(handler);
    return function () {
      set.delete(handler);
    };
  }

  var PHASE = Object.freeze({
    IDLE: 'idle',
    SCANNING: 'scanning',
    READY: 'ready',
    INJECTING: 'injecting',
    ATTACHED: 'attached',
    FAILED: 'failed'
  });

  var bridge = {
    info: function () { return send('app:info'); },
    setTheme: function (mode) { return send('theme:set', [mode]); },
    readSettings: function (target) { return send('settings:read', [target]); },
    writeModSettings: function (patch, target) { return send('settings:write-mod', [patch, target]); },
    writeAppSettings: function (patch) { return send('settings:write-app', [patch]); },
    relocateModConfig: function (target) { return send('settings:relocate', [target]); },

    listPlugins: function () { return send('plugin:list'); },
    inspectPlugin: function (sourcePath) { return send('plugin:inspect', [sourcePath]); },
    /* Drag-and-drop over HTML5 has no absolute paths inside WebView2 (the `File.path` field was an
       Electron extension). The host turns an OS-level drop into `__bt_droppedPath`, and this returns
       whatever it last got, so the existing drop handler keeps working with one line changed. */
    /* WebView2 里的 HTML5 拖放拿不到绝对路径（`File.path` 是 Electron 的扩展）。宿主把系统级投放
       转成 `__bt_droppedPath`，这里返回最后一次拿到的值，于是现有的投放处理器只改一行就能继续用。 */
    pathForDroppedFile: function () { return window.__bt_droppedPath || ''; },
    importPlugin: function (sourcePath) { return send('plugin:import', [sourcePath]); },
    /* A dropped file has bytes but no path, so it is parked by the host and handed back as a path
       the ordinary install sequence can use. */
    /* 拖进来的文件有字节但没有路径，所以交给宿主暂存，再拿回一个普通安装流程能用的路径。 */
    stagePluginFile: function (name, base64) { return send('plugin:stage-bytes', [name, base64]); },
    relaunchElevated: function () { return send('app:elevate'); },
    onPluginProgress: function (handler) { return on('plugin:progress', handler); },
    setPluginEnabled: function (id, enabled) { return send('plugin:set-enabled', [id, enabled === true]); },
    removePlugin: function (id) { return send('plugin:remove', [id]); },
    openPluginFolder: function (id) { return send('plugin:open-folder', [id]); },
    readPluginSettings: function (id) { return send('plugin:config-read', [id]); },
    writePluginSettings: function (id, patch) { return send('plugin:config-write', [id, patch]); },

    /* The store is three calls, not a stream: one catalogue, one pass over the release versions it
       named, then one download per install. All of them are slow enough to be answered off the UI
       thread by the host (see `store:…` in main.rs). */
    /* 商店是三次调用，不是一条流：先取一次目录，再对目录里写到的那些发行版查一遍版本，每次安装再下载
       一次。它们都慢到必须由宿主在界面线程外回答（见 main.rs 的 `store:…`）。 */
    storeCatalog: function () { return send('store:catalog'); },
    storeVersions: function (links, fresh) { return send('store:versions', [links || [], fresh === true]); },
    storeInstall: function (url) { return send('store:install', [url]); },
    /* Bytes while an install is in flight. The card puts a progress bar where its button was; the
       reply to `storeInstall` only arrives once the jar is on disk, which is far too late to draw
       anything moving. */
    /* 安装在途时的字节数。卡片会把按钮的位置换成进度条；`storeInstall` 的应答要等 jar 落盘才回来，
       那时候已经来不及画"正在动"的任何东西。 */
    onStoreProgress: function (handler) { return on('store:progress', handler); },

    listTargets: function (options) { return send('inject:list-targets', [options]); },
    inject: function (pid) { return send('inject:start', [pid]); },
    cancel: function () { return send('inject:cancel'); },
    readLog: function (lines) { return send('log:read', [lines]); },

    /* Replays and islands: managing the files the `bridgetap-replays` plugin keeps, plus the
       one-line requests that make the running game act on them. `game()` is the freshness probe —
       the plugin rewrites `data/heartbeat` a few times a second while a client is open. */
    /* 回放与岛屿：管理 `bridgetap-replays` 插件保存的文件，外加让运行中的游戏照做的那一行请求。
       `game()` 是"游戏还在吗"的探针——客户端开着时插件每秒钟会重写几次 `data/heartbeat`。 */
    media: {
      list: function (kind) { return send('media:list', [kind]); },
      rename: function (kind, file, name) { return send('media:rename', [kind, file, name]); },
      remove: function (kind, file) { return send('media:delete', [kind, file]); },
      // One round trip for a whole selection. Looping `remove` costs one webview trip per file.
      // 整个选择只走一次往返。循环调 `remove` 是每个文件一次 webview 往返。
      removeMany: function (kind, files) { return send('media:delete-many', [kind, files]); },
      protect: function (file, on) { return send('media:protect', [file, on === true]); },
      protectMany: function (files, on) { return send('media:protect-many', [files, on === true]); },
      importFile: function (kind) { return send('media:import', [kind]); },
      importBytes: function (kind, name, base64) { return send('media:import-bytes', [kind, name, base64]); },
      reveal: function (kind, file) { return send('media:reveal', [kind, file || '']); },
      // Uploads the file and returns the public link; the host opens it in the browser.
      // 上传文件并返回公开链接；由宿主在浏览器里打开。
      share: function (file) { return send('media:share', [file]); },
      webViewer: function (file) { return send('media:web-viewer', [file]); },
      request: function (command) { return send('media:request', [command]); },
      game: function () { return send('media:game'); }
    },

    openFolder: function (which) { return send('app:open-folder', [which]); },
    window: function (op) { return send('window:control', [op]); },
    windowOpacity: function (dim) { return send('window:opacity', [dim === true]); },
    // Bring the window to the front of the ordinary stack, once. No on/off pair: the host enters and
    // leaves the topmost band back to back, so nothing stays pinned above other windows.
    // 把窗口提到普通层级的最前面一次。没有开关成对：宿主背靠背进入又退出 topmost 组，没有任何东西
    // 会一直钉在其他窗口之上。
    raiseWindow: function () { return send('window:raise'); },
    onWindowOpacityReset: function (handler) { return on('window:opacity-reset', handler); },
    onWindowState: function (handler) { return on('window:state', handler); },

    listLocales: function () { return send('i18n:index'); },
    loadLocale: function (code) { return send('i18n:load', [code]); },
    exportLogs: function () { return send('log:export'); },
    uninstall: function (options) { return send('app:uninstall', [options]); },

    update: {
      check: function (options) { return send('update:check', [options]); },
      probeMirrors: function (assetUrl) { return send('update:probe-mirrors', [assetUrl]); },
      routes: function () { return send('update:routes'); },
      download: function (update, mirrorId) { return send('update:download', [update, mirrorId]); },
      apply: function (file) { return send('update:apply', [file]); },
      onAvailable: function (handler) { return on('update:available', handler); },
      onProgress: function (handler) { return on('update:progress', handler); },
      onMirror: function (handler) { return on('update:mirror', handler); }
    },

    onEvent: function (handler) { return on('app:event', handler); },

    PHASE: PHASE
  };

  Object.freeze(bridge);
  window.bridge = bridge;

  /*
   * Window dragging.
   *
   * Electron honours `-webkit-app-region: drag`; WebView2 ignores it entirely, so the title bar would
   * be dead. The host cannot borrow the window manager's caption drag either — every caption route
   * (`WM_NCLBUTTONDOWN` + `HTCAPTION`, and `WM_SYSCOMMAND` + `SC_MOVE`, which ends up sending the
   * former) shares one click record, and a caption click that lands inside the double-click interval
   * of the click that activated the window is read as a double click: the window maximises on what
   * the user experienced as a single click. So the drag happens here instead — the page follows the
   * pointer and tells the host how far it moved. No caption semantics, and "double click = maximise"
   * stays the only meaning the title bar has. Anything inside `.titlebar__actions` is excluded so
   * the buttons stay clickable.
   *
   * 窗口拖动。
   *
   * Electron 认 `-webkit-app-region: drag`，WebView2 完全忽略它，标题栏于是会变成死的。宿主也没法
   * 借窗口管理器的标题栏拖动：每条标题栏路径（`WM_NCLBUTTONDOWN` + `HTCAPTION`，以及最终会发出前者的
   * `WM_SYSCOMMAND` + `SC_MOVE`）共用同一份点击记录，而落在"激活这块窗口的那一次点击"双击间隔内的
   * 标题栏点击会被当成双击——用户只点了一下，窗口却最大化了。所以拖动放在这里做：页面跟着指针走，
   * 把位移报给宿主。没有标题栏语义，"双击 = 最大化"就是标题栏唯一的含义。`.titlebar__actions` 里面的
   * 东西被排除，按钮照常可点。
   */
  var dragStart = null;

  function onTitlebar(target) {
    var titlebar = target.closest ? target.closest('.titlebar') : null;
    return titlebar && !target.closest('.titlebar__actions');
  }

  // `screenX` / `screenY` are CSS pixels; the host positions the window in physical pixels. Scaling
  // here keeps a 150% display from dragging the window at two thirds of the pointer speed.
  // `screenX` / `screenY` 是 CSS 像素，宿主按物理像素摆窗口。在这里换算，150% 缩放时窗口才不会只跟到
  // 指针速度的三分之二。
  function screenPoint(event) {
    var scale = window.devicePixelRatio || 1;
    return [Math.round(event.screenX * scale), Math.round(event.screenY * scale)];
  }

  document.addEventListener('mousedown', function (event) {
    if (event.button !== 0 || !onTitlebar(event.target)) {
      return;
    }
    dragStart = { x: event.screenX, y: event.screenY, active: false };
  });

  document.addEventListener('mousemove', function (event) {
    if (!dragStart) {
      return;
    }
    if (!(event.buttons & 1)) {
      dragStart = null;
      return;
    }
    if (!dragStart.active) {
      // A few pixels of slack, so a click that wobbles is still a click and still reaches `dblclick`.
      // 留几像素余量，手抖的单击仍然是单击，仍然能触发 `dblclick`。
      if (Math.abs(event.screenX - dragStart.x) < 3 && Math.abs(event.screenY - dragStart.y) < 3) {
        return;
      }
      dragStart.active = true;
      var from = screenPoint(event);
      window.ipc.postMessage(JSON.stringify({ id: 0, channel: 'window:drag-start', args: from }));
      return;
    }
    window.ipc.postMessage(JSON.stringify({ id: 0, channel: 'window:drag-move', args: screenPoint(event) }));
  });

  document.addEventListener('mouseup', function () {
    if (!dragStart) {
      return;
    }
    var moved = dragStart.active;
    dragStart = null;
    if (moved) {
      window.ipc.postMessage(JSON.stringify({ id: 0, channel: 'window:drag-end', args: [] }));
    }
  });

  document.addEventListener('dblclick', function (event) {
    if (!onTitlebar(event.target)) {
      return;
    }
    window.bridge.window('maximize');
  });
})();
