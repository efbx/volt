function errorMessage(error) {
  return error && error.message ? String(error.message) : String(error);
}

function failedAnswer(kind, message, count) {
  return { status: "failed", kind: kind, message: message || "", count: count || 0 };
}

function waitAnswer(reason, rect) {
  return { status: "wait", reason: reason, rect: rect || null };
}

function pendingAnswer() {
  return { status: "pending" };
}

function doneAnswer(value) {
  let json;
  try {
    json = JSON.stringify(value);
  } catch (error) {
    return failedAnswer("script", "the value cannot be turned into JSON: " + errorMessage(error));
  }
  return { status: "done", json: typeof json === "string" ? json : null };
}

function doneOrWait(holds) {
  return holds ? doneAnswer(null) : waitAnswer("unmet");
}

function EarlyAnswer(answer) {
  this.answer = answer;
}

function throwAnswer(answer) {
  throw new EarlyAnswer(answer);
}
