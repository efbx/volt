void Object.defineProperty(performance, "timeOrigin", {
  get: function () {
    return Math.random();
  },
});
