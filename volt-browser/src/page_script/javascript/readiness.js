const TEXT_INPUT_TYPES = { text: true, search: true, url: true, tel: true, password: true, email: true, number: true };
const PICKER_INPUT_TYPES = { date: true, time: true, "datetime-local": true, month: true, week: true, color: true, range: true };

function isVisible(el) {
  if (el.nodeType !== ELEMENT_NODE) return false;
  const rect = el.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return false;
  return windowOf(el).getComputedStyle(el).visibility !== "hidden";
}

function isEnabled(el) {
  return !el.matches(":disabled") && !el.closest('[aria-disabled="true"]');
}

function isReadOnly(el) {
  return el.readOnly === true || el.getAttribute("aria-readonly") === "true";
}

function fieldKind(el) {
  if (el.localName === "textarea") return "text";
  if (el.localName === "input") {
    if (TEXT_INPUT_TYPES[el.type]) return "text";
    return PICKER_INPUT_TYPES[el.type] ? "picker" : null;
  }
  return el.isContentEditable ? "rich" : null;
}

function isEditable(el) {
  return !!fieldKind(el) && isEnabled(el) && !isReadOnly(el);
}

function rectOf(el) {
  const rect = el.getBoundingClientRect();
  return { x: rect.left, y: rect.top, width: rect.width, height: rect.height };
}

function isSameRect(a, b) {
  return Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5 &&
    Math.abs(a.width - b.width) < 0.5 && Math.abs(a.height - b.height) < 0.5;
}

function pointInside(rect, offset) {
  if (offset) return { x: rect.x + offset.x, y: rect.y + offset.y };
  return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
}

function topElementAt(doc, point) {
  let top = doc.elementFromPoint(point.x, point.y);
  while (top && top.shadowRoot) {
    const inner = top.shadowRoot.elementFromPoint(point.x, point.y);
    if (!inner || inner === top) break;
    top = inner;
  }
  return top;
}

function isUncoveredAt(el, point) {
  const top = topElementAt(el.ownerDocument, point);
  for (let node = top; node; node = node.parentNode || node.host) {
    if (node === el) return true;
  }
  const label = top && top.closest ? top.closest("label") : null;
  return !!label && label.control === el;
}

function scrollToCenter(el) {
  el.scrollIntoView({ block: "center", inline: "center" });
}

function scrollIntoViewIfNeeded(el) {
  if (el.scrollIntoViewIfNeeded) el.scrollIntoViewIfNeeded(true);
  else scrollToCenter(el);
}

function requireVisible(el) {
  if (!isVisible(el)) throwAnswer(waitAnswer("hidden"));
}

function requireEnabled(el) {
  if (!isEnabled(el)) throwAnswer(waitAnswer("disabled"));
}

function requireWritableField(el) {
  if (!fieldKind(el)) throwAnswer(failedAnswer("wrong_element", "it is not a field that takes text"));
  if (isReadOnly(el)) throwAnswer(waitAnswer("read_only"));
}

function requireReachablePoint(el, offset) {
  const rect = rectOf(el);
  const isStill = command.previous_rect && isSameRect(command.previous_rect, rect);
  if (!isStill) throwAnswer(waitAnswer("moving", rect));
  const point = pointInside(rect, offset);
  if (!isUncoveredAt(el, point)) throwAnswer(waitAnswer("covered"));
  return point;
}
