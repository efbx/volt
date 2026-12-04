const ORDERED_NODE_SNAPSHOT = 7;
const UNSEARCHED_TAGS = { SCRIPT: true, STYLE: true, NOSCRIPT: true, TEMPLATE: true };

function quote(value) {
  return '"' + String(value).replace(/\\/g, "\\\\").replace(/"/g, '\\"') + '"';
}

function findInnermost(root, matches) {
  return query(root, "*").filter(function (el) {
    if (UNSEARCHED_TAGS[el.tagName] || !matches(writtenText(el))) return false;
    return !Array.from(el.children).some(function (child) {
      return !UNSEARCHED_TAGS[child.tagName] && matches(writtenText(child));
    });
  });
}

function findLinks(root, matches) {
  return query(root, "a[href]").filter(function (link) {
    return matches(visibleText(link));
  });
}

function attributeFinder(attribute) {
  return function (root, value) {
    const matches = containingMatcher(value);
    return query(root, "[" + attribute + "]").filter(function (el) {
      return matches(el.getAttribute(attribute));
    });
  };
}

function findByLabel(root, value) {
  const matches = containingMatcher(value);
  const found = [];
  query(root, "label").forEach(function (label) {
    if (label.control && matches(label.textContent)) found.push(label.control);
  });
  query(root, "[aria-label]").forEach(function (el) {
    if (matches(el.getAttribute("aria-label"))) found.push(el);
  });
  query(root, "[aria-labelledby]").forEach(function (el) {
    const tree = el.getRootNode();
    const text = el.getAttribute("aria-labelledby").split(/\s+/).map(function (id) {
      const label = id && tree.getElementById ? tree.getElementById(id) : null;
      return label ? label.textContent : "";
    }).join(" ");
    if (matches(text)) found.push(el);
  });
  return found;
}

function findByXpath(root, path) {
  if (root.nodeType === DOCUMENT_FRAGMENT_NODE) return [];
  const doc = root.ownerDocument || root;
  let found;
  try {
    found = doc.evaluate(path, root, null, ORDERED_NODE_SNAPSHOT, null);
  } catch (error) {
    throwAnswer(failedAnswer("invalid_selector", errorMessage(error)));
  }
  const elements = [];
  for (let index = 0; index < found.snapshotLength; index += 1) {
    const node = found.snapshotItem(index);
    if (node.nodeType === ELEMENT_NODE) elements.push(node);
  }
  return elements;
}

const finders = {
  css: query,
  xpath: findByXpath,
  id: function (root, value) {
    return query(root, "#" + CSS.escape(value));
  },
  name: function (root, value) {
    return query(root, "[name=" + quote(value) + "]");
  },
  tag: function (root, value) {
    return query(root, CSS.escape(value));
  },
  class: function (root, value) {
    return query(root, "." + CSS.escape(value));
  },
  text: function (root, value) {
    return findInnermost(root, exactMatcher(value));
  },
  text_containing: function (root, value) {
    return findInnermost(root, containingMatcher(value));
  },
  link: function (root, value) {
    return findLinks(root, exactMatcher(value));
  },
  link_containing: function (root, value) {
    return findLinks(root, containingMatcher(value));
  },
  label: findByLabel,
  placeholder: attributeFinder("placeholder"),
  alt: attributeFinder("alt"),
  title: attributeFinder("title"),
  test_id: function (root, value) {
    return query(root, "[data-testid=" + quote(value) + "]");
  }
};

function find(root, by) {
  return finders[by.strategy](root, by.value);
}
