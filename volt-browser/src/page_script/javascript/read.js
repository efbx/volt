const matchReadCommands = {
  exists: function (found) {
    return doneAnswer(found.length > 0);
  },
  count: function (found) {
    return doneAnswer(found.length);
  },
  texts: function (found) {
    return doneAnswer(found.map(function (el) {
      return visibleText(el).trim();
    }));
  },
  is_visible: function (found) {
    if (found.length > 1) return failedAnswer("ambiguous", "", found.length);
    return doneAnswer(found.length === 1 && isVisible(found[0]));
  }
};

const elementReadCommands = {
  text: function (el) {
    return visibleText(el).trim();
  },
  text_content: function (el) {
    return el.textContent;
  },
  inner_html: function (el) {
    return el.innerHTML;
  },
  outer_html: function (el) {
    return el.outerHTML;
  },
  attribute: function (el, name) {
    return el.getAttribute(name);
  },
  property: function (el, name) {
    return el[name];
  },
  value: function (el) {
    if (!("value" in el)) throwAnswer(failedAnswer("wrong_element", "it has no value"));
    return String(el.value);
  },
  style: function (el, name) {
    return windowOf(el).getComputedStyle(el).getPropertyValue(name);
  },
  rect: rectOf,
  tag: function (el) {
    return el.localName;
  },
  is_enabled: isEnabled,
  is_editable: isEditable,
  is_checked: isChecked,
  is_selected: function (el) {
    return el.localName === "option" ? el.selected : isChecked(el);
  },
  is_focused: hasFocus
};
