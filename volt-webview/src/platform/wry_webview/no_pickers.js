(function () {
  function refusePicker(field) {
    if (!(field instanceof HTMLInputElement) || (field.type !== "file" && field.type !== "color")) {
      return false;
    }
    if (field.type === "file") field.dispatchEvent(new Event("cancel", { bubbles: true }));
    return true;
  }

  addEventListener("click", function (event) {
    const clicked = event.composedPath ? event.composedPath()[0] : event.target;
    if (refusePicker(clicked)) event.preventDefault();
  }, true);

  const openPicker = HTMLInputElement.prototype.showPicker;
  if (openPicker) {
    HTMLInputElement.prototype.showPicker = function showPicker() {
      if (!refusePicker(this)) return openPicker.apply(this, arguments);
    };
  }
})();
