const BUTTON_INPUT_TYPES = { button: true, submit: true, reset: true };

function collapseSpaces(text) {
  return String(text === null || text === undefined ? "" : text).replace(/\s+/g, " ").trim();
}

function exactMatcher(value) {
  const wanted = collapseSpaces(value);
  return function (text) {
    return collapseSpaces(text) === wanted;
  };
}

function containingMatcher(value) {
  const wanted = collapseSpaces(value).toLowerCase();
  return function (text) {
    return collapseSpaces(text).toLowerCase().indexOf(wanted) >= 0;
  };
}

function writtenText(el) {
  if (el.localName === "input" && BUTTON_INPUT_TYPES[el.type]) return el.value;
  return el.textContent;
}

function visibleText(el) {
  return typeof el.innerText === "string" ? el.innerText : el.textContent || "";
}
