function submit(el) {
  const form = el.localName === "form" ? el : el.form || el.closest("form");
  if (!form) throwAnswer(failedAnswer("wrong_element", "it is not inside a form"));
  if (form.requestSubmit) form.requestSubmit();
  else form.submit();
}

function isChecked(el) {
  if (el.localName === "input" && (el.type === "checkbox" || el.type === "radio")) return el.checked;
  const state = el.getAttribute("aria-checked");
  if (state === null) throwAnswer(failedAnswer("wrong_element", "it is not a checkbox or a radio button"));
  return state === "true";
}

function setChecked(el, checked) {
  if (isChecked(el) === checked) return;
  if (!checked && el.localName === "input" && el.type === "radio") {
    throwAnswer(failedAnswer("wrong_element", "a radio button cannot be unchecked"));
  }
  click(el, { button: "left", count: 1, modifiers: {} });
  if (isChecked(el) !== checked) throwAnswer(failedAnswer("wrong_element", "the click did not change its state"));
}

function selectOptions(el, choices) {
  if (el.localName !== "select") throwAnswer(failedAnswer("wrong_element", "it is not a select element"));
  requireVisible(el);
  requireEnabled(el);
  if (!el.multiple && choices.length !== 1) throwAnswer(failedAnswer("wrong_element", "it takes exactly one option"));
  const options = Array.from(el.options);
  const chosen = choices.map(function (choice) {
    const option = "index" in choice ? options[choice.index] : options.filter(function (candidate) {
      if ("value" in choice) return candidate.value === choice.value;
      return collapseSpaces(candidate.label || candidate.text) === collapseSpaces(choice.label);
    })[0];
    if (!option) throwAnswer(failedAnswer("wrong_element", "it has no such option"));
    return option;
  });
  options.forEach(function (option) {
    option.selected = chosen.indexOf(option) >= 0;
  });
  sendPlainEvent(el, "input");
  sendPlainEvent(el, "change");
}
