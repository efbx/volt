function setValue(el, value) {
  const win = windowOf(el);
  const ElementClass = el.localName === "textarea" ? win.HTMLTextAreaElement : win.HTMLInputElement;
  Object.getOwnPropertyDescriptor(ElementClass.prototype, "value").set.call(el, value);
}

function contentRange(el) {
  const range = el.ownerDocument.createRange();
  range.selectNodeContents(el);
  return range;
}

function selectRange(el, range) {
  const selection = windowOf(el).getSelection();
  selection.removeAllRanges();
  selection.addRange(range);
}

function selectText(el) {
  if (el.select) el.select();
  else selectRange(el, contentRange(el));
}

function putCaretAtEnd(el) {
  const range = contentRange(el);
  range.collapse(false);
  selectRange(el, range);
}

function putCaretInside(el) {
  const selection = windowOf(el).getSelection();
  if (!selection.rangeCount || !el.contains(selection.anchorNode)) putCaretAtEnd(el);
}

function putCaretAt(el, index) {
  try {
    el.setSelectionRange(index, index);
  } catch (error) {}
}

function selectedSpan(el) {
  let start = null;
  let end = null;
  try {
    start = el.selectionStart;
    end = el.selectionEnd;
  } catch (error) {
    start = null;
  }
  if (typeof start !== "number" || typeof end !== "number") {
    return { start: el.value.length, end: el.value.length };
  }
  return { start: start, end: end };
}

function fill(el, text) {
  requireVisible(el);
  requireEnabled(el);
  requireWritableField(el);
  const inputType = text ? "insertText" : "deleteContentBackward";
  focus(el);
  if (fieldKind(el) === "rich") {
    el.textContent = text;
    putCaretAtEnd(el);
    return sendInputEvent(el, inputType, text || null);
  }
  setValue(el, text);
  sendInputEvent(el, inputType, text || null);
  sendPlainEvent(el, "change");
}

function takesKeys(el) {
  return isEditable(el) && fieldKind(el) !== "picker";
}

function insertText(el, text) {
  if (!takesKeys(el)) return;
  if (fieldKind(el) === "rich") {
    putCaretInside(el);
    if (el.ownerDocument.execCommand("insertText", false, text)) return;
    el.appendChild(el.ownerDocument.createTextNode(text));
    return sendInputEvent(el, "insertText", text);
  }
  const selected = selectedSpan(el);
  const value = el.value.slice(0, selected.start) + text + el.value.slice(selected.end);
  if (el.maxLength >= 0 && value.length > el.maxLength) return;
  if (!sendBeforeInputEvent(el, "insertText", text)) return;
  setValue(el, value);
  putCaretAt(el, selected.start + text.length);
  sendInputEvent(el, "insertText", text);
}

function previousIndex(text, index) {
  return index - (Array.from(text.slice(0, index)).pop() || "").length;
}

function nextIndex(text, index) {
  return index + (Array.from(text.slice(index))[0] || "").length;
}

function erase(el, forward) {
  if (!takesKeys(el)) return;
  if (fieldKind(el) === "rich") {
    putCaretInside(el);
    el.ownerDocument.execCommand(forward ? "forwardDelete" : "delete");
    return;
  }
  const erased = selectedSpan(el);
  if (erased.start === erased.end) {
    if (forward) erased.end = nextIndex(el.value, erased.end);
    else erased.start = previousIndex(el.value, erased.start);
  }
  if (erased.start === erased.end) return;
  const inputType = forward ? "deleteContentForward" : "deleteContentBackward";
  if (!sendBeforeInputEvent(el, inputType, null)) return;
  setValue(el, el.value.slice(0, erased.start) + el.value.slice(erased.end));
  putCaretAt(el, erased.start);
  sendInputEvent(el, inputType, null);
}

function moveCaret(el, key) {
  if (fieldKind(el) !== "text") return;
  const selected = selectedSpan(el);
  if (key === "Home") putCaretAt(el, 0);
  else if (key === "End") putCaretAt(el, el.value.length);
  else if (key === "ArrowLeft") putCaretAt(el, previousIndex(el.value, selected.start));
  else putCaretAt(el, nextIndex(el.value, selected.end));
}
