const documentCommands = {
  url: function () {
    return doneAnswer(location.href);
  },
  title: function () {
    return doneAnswer(document.title);
  },
  html: function () {
    return doneAnswer(document.documentElement ? document.documentElement.outerHTML : "");
  },
  user_agent: function () {
    return doneAnswer(String(navigator.userAgent));
  },
  replace_document: function (html) {
    document.open();
    document.write(html);
    document.close();
    return doneAnswer(null);
  }
};
