const elementActCommands = {
  click: click,
  hover: hover,
  focus: focus,
  blur: blur,
  fill: fill,
  type_text: typeText,
  press: press,
  set_checked: setChecked,
  select: selectOptions,
  submit: submit,
  scroll_into_view: scrollToCenter,
  scroll_to: function (el, point) {
    el.scrollTo(point.x, point.y);
  },
  scroll_by: function (el, delta) {
    el.scrollBy(delta.x, delta.y);
  },
  select_text: function (el) {
    focus(el);
    selectText(el);
  },
  dispatch: dispatch
};
