const { invoke } = window.__TAURI__.core;

const REFRESH_MS = 3000;
const $ = (selector) => document.querySelector(selector);

function duration(seconds) {
  if (seconds < 60) return `${seconds}s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)}m`;
  if (seconds < 86400) return `${Math.floor(seconds / 3600)}h`;
  return `${Math.floor(seconds / 86400)}d`;
}

// Folder and process names are untrusted: only ever set them as text.
function cell(className, text = "", title = "") {
  const span = document.createElement("span");
  span.className = className;
  span.textContent = text;
  if (title) span.title = title;
  return span;
}

function runningRow(server) {
  const row = document.createElement("li");
  row.classList.toggle("stale", server.stale);
  const age = duration(server.uptime_secs) + (server.stale ? " !" : "");
  row.append(
    cell("dot"),
    cell("port", `:${server.port}`),
    cell("kind", server.kind, server.kind),
    cell("project", server.project ?? "—", server.project ?? ""),
    cell("age", age, server.stale ? "Running for a day or more" : ""),
    cell("actions"),
  );
  return row;
}

function stoppedRow(entry) {
  const row = document.createElement("li");
  row.className = "stopped";
  const ago = duration(Math.max(0, Math.floor(Date.now() / 1000) - entry.stopped_at));
  const project = entry.project ? ` (${entry.project})` : "";
  const text = cell("project", `stopped ${ago} ago${project}`);
  text.style.gridColumn = "3 / 6";
  row.append(cell("dot"), cell("port", `:${entry.port}`), text, cell("actions"));
  return row;
}

function render({ running, stopped }) {
  const dev = running.filter((s) => s.is_dev);
  const other = running.filter((s) => !s.is_dev);
  $("#servers").replaceChildren(...dev.map(runningRow), ...stopped.map(stoppedRow));
  $("#empty").hidden = dev.length + stopped.length > 0;
  $("#other").hidden = other.length === 0;
  $("#other summary").textContent = `Other apps (${other.length})`;
  $("#other ul").replaceChildren(...other.map(runningRow));
}

async function refresh() {
  try {
    render(await invoke("list_servers"));
    $("#error").hidden = true;
  } catch (error) {
    $("#error").textContent = String(error);
    $("#error").hidden = false;
  }
}

// A hidden window is not worth scanning for.
setInterval(() => document.visibilityState === "visible" && refresh(), REFRESH_MS);
document.addEventListener("visibilitychange", refresh);
window.addEventListener("focus", refresh);
refresh();
