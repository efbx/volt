const MARK_PROPERTY = "__volt_browser_mark";

function siteHasNoStep(distance) {
  const navigation = window.navigation;
  return !!navigation && navigation[distance > 0 ? "canGoForward" : "canGoBack"] === false;
}

function historyIsOnlyThisSite() {
  return history.length <= Math.max(window.navigation.entries().length, 1);
}

function historyCommand(distance) {
  return function () {
    if (siteHasNoStep(distance) && historyIsOnlyThisSite()) return doneAnswer(false);
    history.go(distance);
    return doneAnswer(true);
  };
}

const navigationCommands = {
  mark_document: function () {
    Object.defineProperty(window, MARK_PROPERTY, { value: command.number, configurable: true });
    return doneAnswer({ number: command.number, url: location.href });
  },
  wait_for_navigation: function (mark) {
    const isMarked = window[MARK_PROPERTY] === mark.number;
    if ((isMarked && location.href === mark.url) || document.readyState !== "complete") return doneOrWait(false);
    if (isMarked) delete window[MARK_PROPERTY];
    return doneOrWait(true);
  },
  wait_for_load: function (state) {
    return doneOrWait(state === "interactive" ? document.readyState !== "loading" : document.readyState === "complete");
  },
  wait_for_url: function (match) {
    const url = location.href;
    if ("exact" in match) return doneOrWait(url === match.exact);
    if ("prefix" in match) return doneOrWait(url.indexOf(match.prefix) === 0);
    return doneOrWait(url.indexOf(match.containing) >= 0);
  },
  move_to_fragment: function (url) {
    const target = new URL(url).href;
    if (target.split("#")[0] !== location.href.split("#")[0]) return doneAnswer(false);
    location.href = target;
    return doneAnswer(true);
  },
  reload: function () {
    location.reload();
    return doneAnswer(true);
  },
  back: historyCommand(-1),
  forward: historyCommand(1),
  stop: function () {
    window.stop();
    return doneAnswer(null);
  }
};
