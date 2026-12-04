const KEY_CODES = {
  Enter: 13, Tab: 9, Backspace: 8, Delete: 46, Escape: 27, " ": 32,
  ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40,
  Home: 36, End: 35, PageUp: 33, PageDown: 34, Insert: 45,
  Shift: 16, Control: 17, Alt: 18, Meta: 91
};
const CLICKED_BY_SPACE_SELECTOR = 'button,summary,input[type="checkbox"],input[type="radio"],input[type="button"],input[type="submit"],input[type="reset"],[role="button"]';
const CLICKED_BY_ENTER_SELECTOR = 'a[href],button,summary,input[type="button"],input[type="submit"],input[type="reset"],[role="button"]';
const LAST_IN_TAB_ORDER = 32768;

function defaultButton(form) {
  return query(form.getRootNode(), "button,input").find(function (node) {
    return node.form === form && (node.type === "submit" || node.type === "image");
  });
}

function applyEnter(el) {
  if (el.localName === "textarea") return insertText(el, "\n");
  if (fieldKind(el) === "rich") {
    putCaretInside(el);
    if (!el.ownerDocument.execCommand("insertParagraph")) insertText(el, "\n");
    return;
  }
  if (el.matches(CLICKED_BY_ENTER_SELECTOR)) return el.click();
  if (el.localName !== "input" || !el.form) return;
  const button = defaultButton(el.form);
  if (button) button.click();
  else submit(el);
}

function applyTab(el, backwards) {
  const stops = query(el.ownerDocument, FOCUSABLE_SELECTOR).filter(function (node) {
    return node.tabIndex >= 0 && isEnabled(node) && isVisible(node);
  });
  const rank = function (node) {
    return node.tabIndex > 0 ? node.tabIndex : LAST_IN_TAB_ORDER;
  };
  stops.sort(function (a, b) {
    return rank(a) - rank(b);
  });
  const index = stops.indexOf(el);
  let next = stops[index + (backwards ? -1 : 1)];
  if (index < 0) next = backwards ? stops[stops.length - 1] : stops[0];
  if (next) focus(next);
}

function keyInfo(key) {
  let code = "";
  let keyCode = KEY_CODES[key] || 0;
  if (/^[a-z]$/i.test(key)) {
    code = "Key" + key.toUpperCase();
    keyCode = key.toUpperCase().charCodeAt(0);
  } else if (/^[0-9]$/.test(key)) {
    code = "Digit" + key;
    keyCode = key.charCodeAt(0);
  } else if (key === " ") {
    code = "Space";
  } else if (/^F([1-9]|1[0-2])$/.test(key)) {
    code = key;
    keyCode = 111 + Number(key.slice(1));
  } else if (key === "Shift" || key === "Control" || key === "Alt" || key === "Meta") {
    code = key + "Left";
  } else if (keyCode) {
    code = key;
  }
  return { key: key, code: code, keyCode: keyCode, printable: Array.from(key).length === 1 };
}

function sendKeyEvent(el, type, info, modifiers) {
  const win = windowOf(el);
  const event = new win.KeyboardEvent(type, {
    key: info.key,
    code: info.code,
    bubbles: true,
    cancelable: true,
    composed: true,
    view: win,
    ...modifierProperties(modifiers)
  });
  const charCode = type === "keypress" && info.printable ? info.key.codePointAt(0) : 0;
  const keyCode = charCode || info.keyCode;
  Object.defineProperty(event, "keyCode", { get: function () { return keyCode; } });
  Object.defineProperty(event, "which", { get: function () { return keyCode; } });
  Object.defineProperty(event, "charCode", { get: function () { return charCode; } });
  return el.dispatchEvent(event);
}

function applyKeyEffect(el, info, modifiers) {
  const key = info.key;
  if (modifiers.ctrl || modifiers.meta) {
    if (key.toLowerCase() === "a") selectText(el);
    return;
  }
  if (key === "Enter") return applyEnter(el);
  if (key === "Tab") return applyTab(el, !!modifiers.shift);
  if (key === "Backspace" || key === "Delete") return erase(el, key === "Delete");
  if (key === "ArrowLeft" || key === "ArrowRight" || key === "Home" || key === "End") return moveCaret(el, key);
  if (key === " " && el.matches(CLICKED_BY_SPACE_SELECTOR)) return el.click();
  if (info.printable) insertText(el, key);
}

function pressKey(el, key, modifiers, hasEffect) {
  const info = keyInfo(key);
  const typed = (info.printable || key === "Enter") && !modifiers.ctrl && !modifiers.meta;
  let proceed = sendKeyEvent(el, "keydown", info, modifiers);
  if (proceed && typed) proceed = sendKeyEvent(el, "keypress", info, modifiers);
  if (proceed && hasEffect) applyKeyEffect(el, info, modifiers);
  sendKeyEvent(focusedElement(el.ownerDocument) || el, "keyup", info, modifiers);
}

function typeText(el, text) {
  requireVisible(el);
  requireEnabled(el);
  focus(el);
  const setsValueAfterKeys = el.localName === "input" && el.type === "number";
  Array.from(text).forEach(function (letter) {
    pressKey(el, letter === "\n" ? "Enter" : letter, {}, !setsValueAfterKeys);
  });
  if (setsValueAfterKeys && isEnabled(el) && !isReadOnly(el)) {
    setValue(el, el.value + text);
    sendInputEvent(el, "insertText", text);
  }
  if (el.isConnected && fieldKind(el) && fieldKind(el) !== "rich") sendPlainEvent(el, "change");
}

function press(el, arg) {
  requireVisible(el);
  requireEnabled(el);
  focus(el);
  pressKey(el, arg.key, arg.modifiers, true);
}
