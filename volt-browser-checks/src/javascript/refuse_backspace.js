document.getElementsByName("password")[0].addEventListener("beforeinput", function (event) {
  if (event.inputType === "deleteContentBackward") event.preventDefault();
})
