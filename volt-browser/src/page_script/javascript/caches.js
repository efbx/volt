const BASE64_CHUNK = 32768;

function base64(bytes) {
  let text = "";
  for (let start = 0; start < bytes.length; start += BASE64_CHUNK) {
    text += String.fromCharCode.apply(null, bytes.subarray(start, start + BASE64_CHUNK));
  }
  return btoa(text);
}

async function withCache(name, fallback, use) {
  return (await caches.has(name)) ? use(await caches.open(name)) : fallback;
}

async function cachedUrls(cache) {
  return (await cache.keys()).map(function (request) {
    return request.url;
  });
}

async function cachedResponse(cache, url) {
  const response = await cache.match(url);
  if (!response) return null;
  return {
    status: response.status,
    headers: Array.from(response.headers.entries()),
    body: base64(new Uint8Array(await response.arrayBuffer()))
  };
}

const cacheCommands = {
  cache_names: function () {
    return doneOrPending(caches.keys());
  },
  cached_urls: function (name) {
    return doneOrPending(withCache(name, [], cachedUrls));
  },
  cached_response: function (entry) {
    return doneOrPending(withCache(entry.cache, null, function (cache) {
      return cachedResponse(cache, entry.url);
    }));
  },
  delete_cache: function (name) {
    return doneOrPending(caches.delete(name));
  },
  delete_cached_response: function (entry) {
    return doneOrPending(withCache(entry.cache, false, function (cache) {
      return cache.delete(entry.url);
    }));
  }
};
