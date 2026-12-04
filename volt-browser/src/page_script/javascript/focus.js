const FOCUSABLE_SELECTOR = 'a[href],button,input,select,textarea,summary,iframe,[tabindex],[contenteditable=""],[contenteditable="true"]';

function focusedElement(doc) {
  let el = doc.activeElement;
  while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
  return el;
}

function hasFocus(el) {
  return focusedElement(el.ownerDocument) === el;
}

function sendFocusEvent(el, type, bubbles) {
  const win = windowOf(el);
  el.dispatchEvent(new win.FocusEvent(type, { bubbles: bubbles, composed: true, view: win }));
}

function sendBlurEvents(el) {
  sendFocusEvent(el, "blur", false);
  sendFocusEvent(el, "focusout", true);
}

function runAndDetectEvent(el, type, action) {
  let isSent = false;
  const noteEvent = function () {
    isSent = true;
  };
  el.addEventListener(type, noteEvent, true);
  action();
  el.removeEventListener(type, noteEvent, true);
  return isSent;
}

function focus(el) {
  const doc = el.ownerDocument;
  const before = focusedElement(doc);
  if (before === el) return;
  let focusSent = false;
  const blurSent = runAndDetectEvent(before || el, "blur", function () {
    focusSent = runAndDetectEvent(el, "focus", function () {
      el.focus({ preventScroll: true });
    });
  });
  if (focusedElement(doc) !== el) return;
  if (before && before !== doc.body && !blurSent) sendBlurEvents(before);
  if (!focusSent) {
    sendFocusEvent(el, "focus", false);
    sendFocusEvent(el, "focusin", true);
  }
}

function blur(el) {
  if (!hasFocus(el)) return;
  const blurSent = runAndDetectEvent(el, "blur", function () {
    el.blur();
  });
  if (!blurSent) sendBlurEvents(el);
}

function moveFocusOnMouseDown(el) {
  const target = el.closest(FOCUSABLE_SELECTOR);
  if (target && isEnabled(target)) return focus(target);
  const focused = focusedElement(el.ownerDocument);
  if (focused && focused !== el.ownerDocument.body) blur(focused);
}
