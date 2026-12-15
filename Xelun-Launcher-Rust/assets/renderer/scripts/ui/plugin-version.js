/**
 * Ordering two version strings, the way a store needs to.
 *
 * <p>Three sources disagree about how a version is written, and all three reach this function: a
 * plugin's descriptor says `1.1.2`, a GitHub tag says `v1.1.2`, and a release page may say
 * `V1.1.2-beta.2` or `2024.12.13`. Comparing those as text puts `1.10.0` below `1.9.0`, which is the
 * one wrong answer that matters — it would hide an update behind a "you are current".
 *
 * <p>So this follows semver's precedence where the input is semver, and stays useful where it is not:
 *
 *   - everything before the first digit is a prefix and is discarded (`v`, `V`, `release-`);
 *   - `+build` metadata is not precedence, so `1.2.3+build.5` equals `1.2.3`;
 *   - a `-suffix` makes a version *older* than the same version without one, and suffixes are
 *     compared identifier by identifier, with numeric identifiers ordered by value and ranking below
 *     alphanumeric ones (`1.2.0-beta.2` < `1.2.0-beta.10` < `1.2.0-rc.1` < `1.2.0`);
 *   - a missing trailing field is a zero, so `1.1` equals `1.1.0`;
 *   - a string with no digits at all (`nightly`, empty) has no order, and comparing against it
 *     answers "equal" — never "newer", because a store must not offer an update it cannot justify.
 *
 * 比较两个版本字符串，按插件商店需要的口径。
 *
 * <p>三个来源对版本的写法各不相同，而三者都会走到这个函数：插件描述符写 `1.1.2`，GitHub 标签写
 * `v1.1.2`，发行版页面还可能写 `V1.1.2-beta.2` 或 `2024.12.13`。按文本比较会把 `1.10.0` 排到
 * `1.9.0` 下面，而这恰好是唯一要紧的那个错误——它会把一次更新藏在一句"你已经是最新的"后面。
 *
 * <p>所以：语义化的输入按语义化规则走，不是语义化的输入也仍然有用。
 */

/**
 * Compare two version strings.
 *
 * @param {string} left
 * @param {string} right
 * @returns {number} 1 when `left` is newer, -1 when older, 0 when they are the same or cannot be ordered
 */
export function compareVersions(left, right) {
  const one = parseVersion(left);
  const two = parseVersion(right);
  if (!one || !two) {
    return 0;
  }
  const core = compareFields(one.core, two.core);
  if (core !== 0) {
    return core;
  }
  return compareSuffix(one.suffix, two.suffix);
}

/**
 * Whether `remote` is strictly newer than `local`.
 *
 * <p>The one question the store actually asks, wrapped so the call site does not have to remember
 * which side of `compareVersions` it is holding.
 *
 * 云端是否严格比本地新。商店真正要问的就是这一句。
 *
 * @param {string} remote
 * @param {string} local
 * @returns {boolean}
 */
export function isNewer(remote, local) {
  return compareVersions(remote, local) > 0;
}

/**
 * Split a version string into comparable fields.
 *
 * <p>Returns `null` when there is no digit anywhere: `nightly` is a name, not a version, and guessing
 * an order for it would be inventing information.
 *
 * 把版本串拆成可比较的字段。整串里一个数字都没有时返回 `null`：`nightly` 是个名字，不是版本，
 * 替它猜一个顺序等于编造信息。
 */
function parseVersion(value) {
  const text = String(value === null || value === undefined ? '' : value).trim();
  const first = text.search(/[0-9]/);
  if (first < 0) {
    return null;
  }
  const body = text.slice(first);
  // `+` starts build metadata, which semver excludes from precedence on purpose.
  const withoutBuild = body.split('+')[0];
  const dash = withoutBuild.indexOf('-');
  const core = dash < 0 ? withoutBuild : withoutBuild.slice(0, dash);
  const suffix = dash < 0 ? '' : withoutBuild.slice(dash + 1);
  return { core: splitFields(core), suffix: suffix ? splitFields(suffix) : [] };
}

function splitFields(text) {
  return String(text)
    .split(/[._\s]+/)
    .filter((part) => part !== '');
}

function compareFields(left, right) {
  const size = Math.max(left.length, right.length);
  for (let index = 0; index < size; index += 1) {
    // A missing field is a zero: `1.1` and `1.1.0` are the same version, and a tag that dropped the
    // trailing zero must not read as older.
    // 缺少的字段当作零：`1.1` 与 `1.1.0` 是同一个版本，省掉末尾那个零的标签不该读成更旧。
    const one = left[index] === undefined ? '0' : left[index];
    const two = right[index] === undefined ? '0' : right[index];
    const numericOne = /^\d+$/.test(one);
    const numericTwo = /^\d+$/.test(two);
    if (numericOne && numericTwo) {
      const gap = Number(one) - Number(two);
      if (gap !== 0) {
        return gap < 0 ? -1 : 1;
      }
      continue;
    }
    // Mixed or textual fields are compared as text. A store sees `1.0a` and `1.0` far more often than
    // it sees a spec violation worth refusing to answer for.
    // 混合或文本字段按文本比。商店见到 `1.0a` 和 `1.0` 的次数，远比见到一个值得拒绝回答的规范违例多。
    if (one !== two) {
      return one < two ? -1 : 1;
    }
  }
  return 0;
}

function compareSuffix(left, right) {
  if (!left.length && !right.length) {
    return 0;
  }
  // A release outranks its own pre-releases: `1.2.0` is newer than `1.2.0-rc.1`.
  // 正式版高于它自己的预发布：`1.2.0` 比 `1.2.0-rc.1` 新。
  if (!left.length) {
    return 1;
  }
  if (!right.length) {
    return -1;
  }
  const size = Math.max(left.length, right.length);
  for (let index = 0; index < size; index += 1) {
    const one = left[index];
    const two = right[index];
    // Fewer identifiers ranks lower when everything before them matched (`alpha` < `alpha.1`).
    // 前面全等时，标识符更少的那个更低（`alpha` < `alpha.1`）。
    if (one === undefined) {
      return -1;
    }
    if (two === undefined) {
      return 1;
    }
    const numericOne = /^\d+$/.test(one);
    const numericTwo = /^\d+$/.test(two);
    if (numericOne && numericTwo) {
      const gap = Number(one) - Number(two);
      if (gap !== 0) {
        return gap < 0 ? -1 : 1;
      }
    } else if (numericOne !== numericTwo) {
      return numericOne ? -1 : 1;
    } else if (one !== two) {
      return one < two ? -1 : 1;
    }
  }
  return 0;
}
