const storageCommands = {
  storage_get: function (entry) {
    return doneAnswer(window[entry.area].getItem(entry.key));
  },
  storage_set: function (entry) {
    window[entry.area].setItem(entry.key, entry.value);
    return doneAnswer(null);
  },
  storage_remove: function (entry) {
    window[entry.area].removeItem(entry.key);
    return doneAnswer(null);
  },
  storage_clear: function (area) {
    window[area].clear();
    return doneAnswer(null);
  },
  storage_entries: function (area) {
    const store = window[area];
    const pairs = [];
    for (let index = 0; index < store.length; index += 1) {
      pairs.push([store.key(index), store.getItem(store.key(index))]);
    }
    return doneAnswer(pairs);
  }
};
