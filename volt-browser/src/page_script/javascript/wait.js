function hasState(found, state) {
  if (state === "detached") return found.length === 0;
  if (state === "hidden" && found.length === 0) return true;
  const el = onlyElement(found);
  if (state === "attached") return true;
  if (state === "visible") return isVisible(el);
  if (state === "hidden") return !isVisible(el);
  if (state === "enabled") return isEnabled(el);
  if (state === "disabled") return !isEnabled(el);
  if (state === "editable") return isEditable(el);
  if (state === "checked") return isChecked(el);
  if (state === "unchecked") return !isChecked(el);
  if (state === "focused") return hasFocus(el);
  throwAnswer(failedAnswer("script", "unknown state " + state));
}

const matchWaitCommands = {
  wait_for_state: function (found, state) {
    return doneOrWait(hasState(found, state));
  },
  wait_for_text: function (found, text) {
    return doneOrWait(containingMatcher(text)(visibleText(onlyElement(found))));
  }
};
