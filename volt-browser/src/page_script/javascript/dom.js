const ELEMENT_NODE = 1;
const DOCUMENT_FRAGMENT_NODE = 11;
const DOCUMENT_POSITION_FOLLOWING = 4;

function windowOf(node) {
  return (node.ownerDocument || node).defaultView || window;
}

function inDocumentOrder(nodes) {
  return Array.from(new Set(nodes)).sort(function (a, b) {
    if (a === b) return 0;
    return a.compareDocumentPosition(b) & DOCUMENT_POSITION_FOLLOWING ? -1 : 1;
  });
}

function query(root, selector) {
  try {
    return Array.from(root.querySelectorAll(selector));
  } catch (error) {
    throwAnswer(failedAnswer("invalid_selector", errorMessage(error)));
  }
}
