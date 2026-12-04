function modifierProperties(modifiers) {
  return {
    ctrlKey: !!modifiers.ctrl,
    shiftKey: !!modifiers.shift,
    altKey: !!modifiers.alt,
    metaKey: !!modifiers.meta
  };
}

function sendPlainEvent(el, type) {
  el.dispatchEvent(new (windowOf(el).Event)(type, { bubbles: true }));
}

function sendBeforeInputEvent(el, inputType, data) {
  const win = windowOf(el);
  return el.dispatchEvent(new win.InputEvent("beforeinput", {
    bubbles: true, cancelable: true, composed: true, inputType: inputType, data: data
  }));
}

function sendInputEvent(el, inputType, data) {
  const win = windowOf(el);
  el.dispatchEvent(new win.InputEvent("input", { bubbles: true, composed: true, inputType: inputType, data: data }));
}

function dispatch(el, arg) {
  const win = windowOf(el);
  const type = arg.type;
  const init = Object.assign({ bubbles: true, cancelable: true, composed: true }, arg.init || {});
  let EventClass = win.Event;
  if (/^(mouse|click$|dblclick$|contextmenu$|auxclick$)/.test(type)) EventClass = win.MouseEvent;
  else if (/^pointer/.test(type)) EventClass = win.PointerEvent || win.MouseEvent;
  else if (/^key/.test(type)) EventClass = win.KeyboardEvent;
  else if (/^(focus|blur)/.test(type)) EventClass = win.FocusEvent;
  else if (/^(input|beforeinput)$/.test(type)) EventClass = win.InputEvent;
  else if ("detail" in init) EventClass = win.CustomEvent;
  if (EventClass !== win.Event && EventClass !== win.CustomEvent) init.view = win;
  el.dispatchEvent(new EventClass(type, init));
}
