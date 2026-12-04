location.protocol === "chrome-error:"
  ? (((document.documentElement || {}).innerText || "").match(/ERR_[A-Z0-9_]+/) || [""])[0]
  : null
