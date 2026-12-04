function frameDocument(el) {
  let inner = null;
  try {
    inner = el.contentDocument;
  } catch (error) {
    inner = null;
  }
  if (!inner) throwAnswer(failedAnswer("no_such_frame", "it is not a frame of the same site"));
  return inner;
}

function openShadowRoot(el) {
  if (!el.shadowRoot) throwAnswer(failedAnswer("no_such_frame", "it has no open shadow root"));
  return el.shadowRoot;
}

function closest(el, by) {
  if (by.strategy === "css") {
    try {
      return el.closest(by.value);
    } catch (error) {
      throwAnswer(failedAnswer("invalid_selector", errorMessage(error)));
    }
  }
  const matching = new Set(find(el.getRootNode(), by));
  for (let node = el; node; node = node.parentElement) {
    if (matching.has(node)) return node;
  }
  return null;
}

function followStepWithoutArgument(scope, step) {
  if (step === "first") return scope.slice(0, 1);
  if (step === "last") return scope.slice(-1);
  if (step === "visible") return scope.filter(isVisible);
  if (step === "focused") return [focusedElement(document)].filter(Boolean);
  if (step === "frame") return scope.map(frameDocument);
  if (step === "shadow") return scope.map(openShadowRoot);
  if (step === "parent") {
    return inDocumentOrder(scope.map(function (el) {
      return el.parentElement;
    }).filter(Boolean));
  }
  throwAnswer(failedAnswer("script", "unknown step " + step));
}

function followStep(scope, step) {
  if (typeof step === "string") return followStepWithoutArgument(scope, step);
  if ("find" in step) {
    return inDocumentOrder(scope.reduce(function (found, root) {
      return found.concat(find(root, step.find));
    }, []));
  }
  if ("nth" in step) return scope.slice(step.nth, step.nth + 1);
  if ("with_text" in step) {
    const matches = containingMatcher(step.with_text);
    return scope.filter(function (el) {
      return matches(visibleText(el));
    });
  }
  if ("without_text" in step) {
    const matches = containingMatcher(step.without_text);
    return scope.filter(function (el) {
      return !matches(visibleText(el));
    });
  }
  if ("having" in step) {
    return scope.filter(function (el) {
      return find(el, step.having).length > 0;
    });
  }
  if ("not_having" in step) {
    return scope.filter(function (el) {
      return find(el, step.not_having).length === 0;
    });
  }
  if ("or" in step) return inDocumentOrder(scope.concat(elementsAt(step.or)));
  if ("closest" in step) {
    return inDocumentOrder(scope.map(function (el) {
      return closest(el, step.closest);
    }).filter(Boolean));
  }
  throwAnswer(failedAnswer("script", "unknown step"));
}

function elementsAt(path) {
  return path.reduce(followStep, [document]).filter(function (node) {
    return node.nodeType === ELEMENT_NODE;
  });
}

function onlyElement(found) {
  if (found.length === 0) throwAnswer(waitAnswer("missing"));
  if (found.length > 1) throwAnswer(failedAnswer("ambiguous", "", found.length));
  return found[0];
}
