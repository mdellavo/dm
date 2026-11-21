// The DM's narration is plain text with **bold** names and the odd *emphasis*.
// It's escaped first, so nothing it says can become markup.

export function escape(text: string): string {
  return text.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]!);
}

function inline(text: string): string {
  return escape(text)
    .replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*])\*(?!\s)(.+?)\*(?!\*)/g, "$1<em>$2</em>");
}

/// Paragraphs of narration as HTML.
export function narration(text: string): string {
  return text
    .trim()
    .split(/\n\s*\n/)
    .map((paragraph) => `<p>${inline(paragraph.trim()).replace(/\n/g, "<br>")}</p>`)
    .join("");
}

/// Narration still being written: as `narration`, with emphasis cut off partway
/// closed for now, so it doesn't show as asterisks until the rest arrives.
export function draftNarration(text: string): string {
  let closed = text.replace(/\*+$/, "");
  if ((closed.match(/\*\*/g)?.length ?? 0) % 2) closed += "**";
  if ((closed.replace(/\*\*/g, "").match(/\*/g)?.length ?? 0) % 2) closed += "*";
  return narration(closed);
}

export function relativeTime(ms: number): string {
  const seconds = Math.round((Date.now() - ms) / 1000);
  if (seconds < 60) return "just now";
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `${minutes} min ago`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `${hours} h ago`;
  return new Date(ms).toLocaleDateString();
}
