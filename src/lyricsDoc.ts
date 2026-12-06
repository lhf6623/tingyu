import type { LyricLine, LyricsDoc } from "./api";

/**
 * 部分歌词源会把原文和译文写在同一行，用 ^ 分隔，例如：
 *   "You ever wonder why^你曾想知道原因"
 *
 * 这里在歌词进入前端时统一拆成 text + translation，兼容已经落盘的旧缓存。
 * 拆分后桌面歌词的「显示翻译」开关才能生效，整页歌词也能拿到独立译文。
 */
function splitInlineTranslation(line: LyricLine): LyricLine {
  const separator = line.text.indexOf("^");
  if (separator <= 0) return line;
  const text = line.text.slice(0, separator).trim();
  const translation = line.text.slice(separator + 1).trim();
  if (!text || !translation) return line;
  // 极少数歌词会把同一个名字写两遍（如 "2 Chainz ^2 Chainz"），不算译文。
  if (text === translation) return { ...line, text };
  return {
    ...line,
    text,
    // 已经由「同时间戳第二行」合并出的翻译优先，^ 后面的文本兜底。
    translation: line.translation?.trim() || translation,
  };
}

export function normalizeLyricsDoc(doc: LyricsDoc): LyricsDoc {
  if (!doc.lines.some((line) => line.text.includes("^"))) return doc;
  return { ...doc, lines: doc.lines.map(splitInlineTranslation) };
}
