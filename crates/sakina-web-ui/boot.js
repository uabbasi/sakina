import init from "./sakina.js";

const status = document.querySelector("p");
let token = new URLSearchParams(location.hash.slice(1)).get("token");
history.replaceState(null, "", "/");
try {
  if (token) sessionStorage.setItem("sakina.session", token);
  else token = sessionStorage.getItem("sakina.session");
} catch { /* The current tab still works when storage is disabled. */ }

globalThis.sakinaRequest = async body => {
  const response = await fetch("/api", {
    method: "POST", mode: "same-origin", redirect: "error", cache: "no-store",
    headers: {Authorization: "Bearer " + token, "Content-Type": "application/json"},
    body
  });
  if (!response.ok) throw (await response.json()).error;
  return response.text();
};

if (token) {
  document.body.style.margin = "0";
  document.body.style.overflow = "hidden";
  status.hidden = true;
  try {
    await init();
    const ping = () => sakinaRequest('{"method":"ping"}').then(JSON.parse);
    if ((await ping()).desktop) {
      const timer = setInterval(() => ping().catch(() => clearInterval(timer)), 30000);
    }
  }
  catch (error) {
    status.hidden = false;
    status.textContent = "Couldn’t start Sakina. Check that WebAssembly is enabled and reload.";
    console.error(error);
  }
} else {
  status.textContent = "Open the private link from the local Sakina server to access your workspace.";
}
