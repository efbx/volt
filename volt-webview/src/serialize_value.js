(function (value) {
  var json = JSON.stringify(value);
  return typeof json === "string" ? json : null;
})
