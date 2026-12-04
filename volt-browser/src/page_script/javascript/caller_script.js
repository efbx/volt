const callerScriptCommands = {
  evaluate: function () {
    return doneOrPending(callerFunction());
  },
  call: function (arg) {
    return doneOrPending(callerFunction(arg));
  },
  wait_until: function (arg) {
    return doneOrWait(callerFunction(arg));
  }
};

const matchCallCommands = {
  call: function (found, arg) {
    return doneOrPending(callerFunction(onlyElement(found), arg));
  }
};
