const PROMISE_ANSWERS_PROPERTY = "__volt_browser_pending";

function doneOrPending(value) {
  if (!value || typeof value.then !== "function") return doneAnswer(value);
  let promiseAnswers = window[PROMISE_ANSWERS_PROPERTY];
  if (!promiseAnswers) {
    promiseAnswers = {};
    Object.defineProperty(window, PROMISE_ANSWERS_PROPERTY, { value: promiseAnswers, configurable: true });
  }
  const number = command.number;
  promiseAnswers[number] = pendingAnswer();
  value.then(function (settled) {
    promiseAnswers[number] = doneAnswer(settled);
  }, function (error) {
    promiseAnswers[number] = failedAnswer("script", errorMessage(error));
  });
  return pendingAnswer();
}

function takePromiseAnswer() {
  const promiseAnswers = window[PROMISE_ANSWERS_PROPERTY];
  const answer = promiseAnswers && promiseAnswers[command.number];
  if (!answer) return failedAnswer("document_gone");
  if (answer.status === "pending") return answer;
  delete promiseAnswers[command.number];
  if (Object.keys(promiseAnswers).length === 0) delete window[PROMISE_ANSWERS_PROPERTY];
  return answer;
}
