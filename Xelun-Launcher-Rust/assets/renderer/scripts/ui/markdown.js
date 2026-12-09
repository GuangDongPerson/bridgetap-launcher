/**
 * A small Markdown renderer for the update notes.
 *
 * <p>The notes come from a GitHub release body, which is Markdown. Rendered as plain text they are a
 * wall of asterisks and dashes; rendered by a full library they would pull a dependency into an app
 * that otherwise has none.
 *
 * <p>Two properties matter more than coverage:
 *
 * <ol>
 * <li><b>It cannot inject HTML.</b> The input is escaped *before* anything is parsed, so every tag in
 *     the output is one this file wrote. There is no raw-HTML passthrough, no attribute passthrough,
 *     and no case where source text reaches `innerHTML` unescaped. A release body is authored by
 *     someone else; it is untrusted input.</li>
 * <li><b>Links cannot become scripts.</b> `href` is only emitted for `http:` and `https:` after the
 *     URL is escaped, so `javascript:` and `data:` degrade to plain text.</li>
 * </ol>
 *
 * <p>Supported: ATX headings, fenced code, unordered and ordered lists (one level of nesting is
 * flattened rather than dropped), blockquotes, horizontal rules, paragraphs, and inline bold, italic,
 * code, strikethrough and links.
 *
 * 更新说明用的小型 Markdown 渲染器。
 *
 * <p>说明来自 GitHub release 正文，那是 Markdown。按纯文本渲染是一屏星号和短横；交给一个完整库渲染，
 * 又会给一个本来没有依赖的应用塞进一个依赖。
 *
 * <p>比覆盖面更要紧的是两条性质：
 *
 * <ol>
 * <li><b>注入不进 HTML。</b> 输入在任何解析之前就先转义，所以输出里的每个标签都是本文件写的。没有原始
 *     HTML 透传、没有属性透传、也没有任何"源码未经转义就进了 innerHTML"的情况。release 正文是别人写
 *     的，属于不可信输入。</li>
 * <li><b>链接变不成脚本。</b> `href` 只在 `http:` 与 `https:` 时输出，且 URL 也先转义，于是
 *     `javascript:` 与 `data:` 降级成纯文本。</li>
 * </ol>
 *
 * <p>支持：ATX 标题、围栏代码、无序与有序列表（一层嵌套被摊平而不是丢掉）、引用、分隔线、段落，以及
 * 行内的粗体、斜体、代码、删除线与链接。
 */

const ESCAPES = {
  '&': '&amp;',
  '<': '&lt;',
  '>': '&gt;',
  '"': '&quot;',
  "'": '&#39;'
};

function escapeHtml(text) {
  return String(text).replace(/[&<>"']/g, (ch) => ESCAPES[ch]);
}

/** Only these two schemes ever reach an `href`. Everything else stays as text. */
function safeUrl(url) {
  const trimmed = String(url).trim();
  return /^https?:\/\//i.test(trimmed) ? escapeHtml(trimmed) : null;
}

/**
 * Inline spans for one run of text.
 *
 * <p>Escaping happens *here*, as the first step, and not at the call site. It used to be documented as
 * "applied to already-escaped text" and then called with raw input from every block rule, which meant
 * a `<img onerror=…>` in a release body reached the output as a real tag. Escaping inside the function
 * makes the safe path the only path.
 *
 * <p>Order matters after that: code first, because its contents must not be re-read as bold or as a
 * link. The placeholders use a character that cannot appear in the escaped text (U+0000), so a literal
 * "`__BT_CODE_0__`" in the notes cannot collide with a real slot.
 *
 * 一段文本的行内标记。
 *
 * <p>转义**在这里**做，作为第一步，而不是交给调用方。原先注释写的是"作用在已经转义过的文本上"，然后
 * 每个块规则都拿原始输入来调它——于是 release 正文里的 `<img onerror=…>` 会原样变成真标签。把转义放进
 * 函数内部，安全路径就成了唯一路径。
 *
 * <p>之后的顺序要紧：代码最先，因为它的内容不能再被读成粗体或链接。占位符用了一个转义后不可能出现的
 * 字符（U+0000），所以正文里真写了 "`__BT_CODE_0__`" 也不会撞上真正的槽位。
 */
function inline(raw) {
  const escaped = escapeHtml(raw);
  const slots = [];

  let text = escaped.replace(/`([^`]+)`/g, (_, code) => {
    slots.push(`<code>${code}</code>`);
    return `\u0000${slots.length - 1}\u0000`;
  });

  text = text.replace(/!\[([^\]]*)\]\(([^)\s]+)\)/g, (match, alt, url) => {
    const href = safeUrl(url);
    // Images are shown as links, not as images: a release note does not get to load a remote picture
    // into the dialog, and there is no network permission to spend on one.
    // 图片按链接处理而不是图片：一条 release note 不该往弹窗里加载远程图片，也没有网络权限花在这上面。
    return href ? `<a href="${href}" target="_blank" rel="noreferrer">${alt || href}</a>` : escapeHtml(alt);
  });

  text = text.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (match, label, url) => {
    const href = safeUrl(url);
    return href ? `<a href="${href}" target="_blank" rel="noreferrer">${label}</a>` : label;
  });

  text = text
    .replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>')
    .replace(/__([^_]+)__/g, '<strong>$1</strong>')
    .replace(/(^|[^\w*])\*([^*\n]+)\*(?!\w)/g, '$1<em>$2</em>')
    .replace(/(^|[^\w_])_([^_\n]+)_(?!\w)/g, '$1<em>$2</em>')
    .replace(/~~([^~]+)~~/g, '<del>$1</del>');

  return text.replace(/\u0000(\d+)\u0000/g, (_, index) => slots[Number(index)] || '');
}

const RE = {
  fence: /^\s*(```|~~~)\s*([\w+-]*)\s*$/,
  heading: /^\s{0,3}(#{1,6})\s+(.*?)\s*#*\s*$/,
  rule: /^\s{0,3}([-*_])\s*(?:\1\s*){2,}$/,
  quote: /^\s{0,3}>\s?(.*)$/,
  unordered: /^(\s*)[-*+]\s+(.*)$/,
  ordered: /^(\s*)(\d{1,9})[.)]\s+(.*)$/
};

/**
 * Render Markdown to HTML.
 *
 * @param {string} source Markdown text.
 * @returns {string} HTML built entirely from escaped input.
 */
export function renderMarkdown(source) {
  const lines = String(source == null ? '' : source).replace(/\r\n?/g, '\n').split('\n');
  const out = [];
  let index = 0;

  // An open block being accumulated; `null` means nothing is open.
  let paragraph = [];
  let list = null; // { tag: 'ul' | 'ol', items: string[] }

  const flushParagraph = () => {
    if (!paragraph.length) {
      return;
    }
    out.push(`<p>${inline(paragraph.join(' '))}</p>`);
    paragraph = [];
  };

  const flushList = () => {
    if (!list) {
      return;
    }
    const items = list.items.map((item) => `<li>${inline(item)}</li>`).join('');
    out.push(`<${list.tag}>${items}</${list.tag}>`);
    list = null;
  };

  const flushAll = () => {
    flushParagraph();
    flushList();
  };

  while (index < lines.length) {
    const line = lines[index];

    const fence = line.match(RE.fence);
    if (fence) {
      flushAll();
      const marker = fence[1];
      const language = fence[2] || '';
      const body = [];
      index += 1;
      while (index < lines.length && !lines[index].trim().startsWith(marker)) {
        body.push(lines[index]);
        index += 1;
      }
      // Skip the closing fence when there is one; an unterminated fence simply runs to the end.
      // 有闭合围栏就跳过；没闭合的围栏就一直取到末尾。
      index += 1;
      const cls = language ? ` class="language-${escapeHtml(language)}"` : '';
      out.push(`<pre><code${cls}>${escapeHtml(body.join('\n'))}</code></pre>`);
      continue;
    }

    if (!line.trim()) {
      flushAll();
      index += 1;
      continue;
    }

    const rule = line.match(RE.rule);
    if (rule) {
      flushAll();
      out.push('<hr>');
      index += 1;
      continue;
    }

    const heading = line.match(RE.heading);
    if (heading) {
      flushAll();
      const level = heading[1].length;
      out.push(`<h${level}>${inline(heading[2])}</h${level}>`);
      index += 1;
      continue;
    }

    const quote = line.match(RE.quote);
    if (quote) {
      flushAll();
      const body = [];
      while (index < lines.length) {
        const inner = lines[index].match(RE.quote);
        if (!inner) {
          break;
        }
        body.push(inner[1]);
        index += 1;
      }
      out.push(`<blockquote>${inline(body.join(' '))}</blockquote>`);
      continue;
    }

    const unordered = line.match(RE.unordered);
    const ordered = line.match(RE.ordered);
    if (unordered || ordered) {
      flushParagraph();
      const tag = unordered ? 'ul' : 'ol';
      // A list of the other kind ends the current one; the same kind keeps appending, whatever the
      // indent, because nesting is flattened rather than dropped.
      // 换了一种列表就结束当前这个；同一种无论缩进多少都继续追加，因为嵌套是被摊平而不是丢掉。
      if (list && list.tag !== tag) {
        flushList();
      }
      if (!list) {
        list = { tag, items: [] };
      }
      list.items.push((unordered ? unordered[2] : ordered[3]).trim());
      index += 1;
      continue;
    }

    // A plain line: either a new paragraph or a continuation of the one being built.
    flushList();
    paragraph.push(line.trim());
    index += 1;
  }

  flushAll();
  return out.join('\n');
}
