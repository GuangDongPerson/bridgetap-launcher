/**
 * The arithmetic behind the store's download bar.
 *
 * <p>Separated from `app.js` because it is the only part of that screen that can be wrong without
 * looking wrong: a percentage computed off a total that is not there, a size that rounds 1023 KB down
 * to "1.0 MB", a speed that reports the average of a stall. None of those throw, and none of them are
 * visible in a screenshot, so they live where a test can call them.
 *
 * 商店下载条背后的算术。
 *
 * <p>从 `app.js` 里分出来，是因为它是那一屏里唯一"算错了也看不出来"的部分：拿一个不存在的总数算出来的
 * 百分比、把 1023 KB 舍成"1.0 MB"的大小、把一次卡顿平均进去的速度。它们都不会抛异常，也都不会在截图里
 * 显形，所以放在测试能直接调的地方。
 */

/**
 * The three strings the card shows.
 *
 * @param {{received:number, total:number, speed:number, phase:string}} progress
 * @param {(bytes:number)=>string} formatBytes
 * @param {string} doneLabel shown instead of the percentage once the download has finished
 * @returns {{known:boolean, percent:string, size:string, speed:string}}
 */
export function progressView(progress, formatBytes, doneLabel) {
  const received = Math.max(0, Number(progress.received) || 0);
  const total = Math.max(0, Number(progress.total) || 0);
  const known = total > 0;
  const ratio = known ? Math.min(1, received / total) : 0;
  const finished = progress.phase === 'done';
  return {
    known,
    // No total means no percentage: "0%" on a moving bar is a lie, and "—" is not.
    // 没有总数就没有百分比：一根在动的进度条写着"0%"是句假话，写"—"不是。
    percent: finished && doneLabel
      ? doneLabel
      : known
        ? Math.round(ratio * 100) + '%'
        : '—',
    size: known
      ? formatBytes(received) + ' / ' + formatBytes(total)
      : formatBytes(received),
    speed: finished || !(progress.speed > 0) ? '' : formatBytes(progress.speed) + '/s'
  };
}

/**
 * Fold one observation into the running speed.
 *
 * <p>Exponential, weighted towards what just happened but not entirely: a single slow chunk should
 * move the number, and a single fast one should not double it. `now` is in milliseconds, from
 * `performance.now()`.
 *
 * <p>Backwards movement means the host restarted its count — it retried on the next route — so the
 * window restarts there instead of producing a negative rate.
 *
 * 把一次观测并进正在统计的速度。
 *
 * <p>指数平均，偏向刚刚发生的那一段但不完全由它决定：一个慢分块应该让数字动，一个快分块不该让它翻倍。
 * `now` 是毫秒，来自 `performance.now()`。
 *
 * <p>数字倒退意味着宿主重新开始计数了——它换了条线路重试——于是窗口从那里重新开始，而不是算出一个负数。
 *
 * @param {{speed:number, sample:number, sampledAt:number}} previous
 * @param {number} received
 * @param {number} now
 * @returns {{speed:number, sample:number, sampledAt:number}}
 */
export function sampleSpeed(previous, received, now) {
  const speed = Number(previous.speed) || 0;
  const sample = Number(previous.sample) || 0;
  const since = Number(previous.sampledAt) || now;
  const bytes = Math.max(0, Number(received) || 0);

  if (bytes < sample) {
    return { speed, sample: bytes, sampledAt: now };
  }
  const seconds = (now - since) / 1000;
  if (seconds < 0.2) {
    // Too short to divide by: the jitter of a 60 ms window dwarfs the bytes in it.
    // 太短，不够做除数：一个 60 毫秒窗口的抖动比窗口里的字节还大。
    return { speed, sample, sampledAt: since };
  }
  const instant = (bytes - sample) / seconds;
  return {
    speed: speed > 0 ? speed * 0.55 + instant * 0.45 : instant,
    sample: bytes,
    sampledAt: now
  };
}
