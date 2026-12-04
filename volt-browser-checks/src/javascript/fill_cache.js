caches.open("pages").then(function (cache) {
  var answer = new Response("hello", {
    headers: { "content-type": "text/plain" },
  });
  return cache.put("/cached", answer);
});
