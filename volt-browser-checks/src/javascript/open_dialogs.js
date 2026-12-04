void setTimeout(function () {
  window.dialogAnswers = [alert("one") === undefined, confirm("two"), prompt("three")];
}, 0);
