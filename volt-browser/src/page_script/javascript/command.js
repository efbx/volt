const pageCommands = {
  take_promise_answer: takePromiseAnswer,
  ...callerScriptCommands,
  ...documentCommands,
  ...navigationCommands,
  ...storageCommands,
  ...cacheCommands
};
const matchCommands = { ...matchCallCommands, ...matchReadCommands, ...matchWaitCommands };

function carryOutPageCommand(name, arg) {
  return pageCommands[name] ? pageCommands[name](arg) : failedAnswer("script", "unknown command " + name);
}

function carryOutElementCommand(name, found, arg) {
  if (matchCommands[name]) return matchCommands[name](found, arg);
  const el = onlyElement(found);
  if (elementReadCommands[name]) return doneAnswer(elementReadCommands[name](el, arg));
  if (!elementActCommands[name]) return failedAnswer("script", "unknown command " + name);
  elementActCommands[name](el, arg);
  return doneAnswer(null);
}

function carryOutCommand() {
  if (!command.path) return carryOutPageCommand(command.name, command.arg);
  return carryOutElementCommand(command.name, elementsAt(command.path), command.arg);
}

function answerCommand() {
  try {
    return carryOutCommand();
  } catch (error) {
    return error instanceof EarlyAnswer ? error.answer : failedAnswer("script", errorMessage(error));
  }
}
