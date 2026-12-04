const NOT_BUBBLING = { mouseenter: true, mouseleave: true, pointerenter: true, pointerleave: true };
const BUTTON_NUMBERS = { left: 0, middle: 1, right: 2 };
const BUTTON_MASKS = { left: 1, middle: 4, right: 2 };

function sendPointerOrMouseEvent(el, type, point, properties) {
  const win = windowOf(el);
  const init = {
    bubbles: !NOT_BUBBLING[type],
    cancelable: !NOT_BUBBLING[type],
    composed: true,
    view: win,
    detail: properties.detail || 0,
    clientX: point.x,
    clientY: point.y,
    screenX: point.x,
    screenY: point.y,
    button: properties.button || 0,
    buttons: properties.buttons || 0,
    ...modifierProperties(properties.modifiers)
  };
  if (type.indexOf("pointer") === 0 && win.PointerEvent) {
    init.pointerId = 1;
    init.pointerType = "mouse";
    init.isPrimary = true;
    return el.dispatchEvent(new win.PointerEvent(type, init));
  }
  return el.dispatchEvent(new win.MouseEvent(type, init));
}

function sendHoverEvents(el, point, modifiers) {
  ["pointerover", "pointerenter", "mouseover", "mouseenter", "pointermove", "mousemove"].forEach(function (type) {
    sendPointerOrMouseEvent(el, type, point, { modifiers: modifiers });
  });
}

function sendClickEvents(el, point, arg) {
  const button = BUTTON_NUMBERS[arg.button];
  const buttons = BUTTON_MASKS[arg.button];
  const modifiers = arg.modifiers;
  sendHoverEvents(el, point, modifiers);
  for (let count = 1; count <= arg.count; count += 1) {
    sendPointerOrMouseEvent(el, "pointerdown", point, { button: button, buttons: buttons, modifiers: modifiers });
    if (sendPointerOrMouseEvent(el, "mousedown", point, { button: button, buttons: buttons, detail: count, modifiers: modifiers })) {
      moveFocusOnMouseDown(el);
    }
    sendPointerOrMouseEvent(el, "pointerup", point, { button: button, modifiers: modifiers });
    sendPointerOrMouseEvent(el, "mouseup", point, { button: button, detail: count, modifiers: modifiers });
    if (button === 0) sendPointerOrMouseEvent(el, "click", point, { detail: count, modifiers: modifiers });
    else sendPointerOrMouseEvent(el, "auxclick", point, { button: button, detail: count, modifiers: modifiers });
    if (button === 2) sendPointerOrMouseEvent(el, "contextmenu", point, { button: button, modifiers: modifiers });
  }
  if (button === 0 && arg.count === 2) sendPointerOrMouseEvent(el, "dblclick", point, { detail: 2, modifiers: modifiers });
}

function click(el, arg) {
  requireVisible(el);
  requireEnabled(el);
  scrollIntoViewIfNeeded(el);
  sendClickEvents(el, requireReachablePoint(el, arg.offset), arg);
}

function hover(el) {
  requireVisible(el);
  scrollIntoViewIfNeeded(el);
  sendHoverEvents(el, requireReachablePoint(el, null), {});
}
