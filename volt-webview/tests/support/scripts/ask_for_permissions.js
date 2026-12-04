(function () {
  function given() {
    return "given";
  }

  function refused() {
    return "refused";
  }

  function camera() {
    if (!navigator.mediaDevices) return Promise.resolve("refused");
    return navigator.mediaDevices.getUserMedia({ video: true }).then(given, refused);
  }

  function place() {
    return new Promise(function (resolve, reject) {
      navigator.geolocation.getCurrentPosition(resolve, reject);
    }).then(given, refused);
  }

  function notifications() {
    if (typeof Notification === "undefined") return Promise.resolve("refused");
    return Notification.requestPermission().then(function (answer) {
      return answer === "granted" ? "given" : "refused";
    });
  }

  function withinTwoSeconds(answer) {
    const unanswered = new Promise(function (resolve) {
      setTimeout(function () {
        resolve("unanswered");
      }, 2000);
    });
    return Promise.race([answer, unanswered]);
  }

  return Promise.all([camera(), place(), notifications()].map(withinTwoSeconds));
})()
