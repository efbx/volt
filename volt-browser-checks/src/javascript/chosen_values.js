function chosenValues(select) {
  return Array.from(select.selectedOptions).map(function (option) {
    return option.value;
  });
}
