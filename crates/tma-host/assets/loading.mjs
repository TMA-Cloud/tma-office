// Runs before the page's own code: takes over TMA Cloud's light or dark theme, and
// shows how much of the page's code has arrived, the first time a browser downloads it.

const status = document.getElementById('status');
// Named after its contents, so a new version counts as not seen.
const code = document.querySelector('link[rel="preload"][as="fetch"]')?.href;
const KEY = `tma-office.loaded.${location.pathname}`;

// The web app keeps its choices under this key, on the same address; "System" leaves it to the browser.
function theme() {
  try {
    const chosen = /\btheme:(Light|Dark)\b/.exec(localStorage.getItem('tma-prefs') ?? '')?.[1];
    document.documentElement.style.colorScheme = chosen?.toLowerCase() ?? '';
  } catch {
    // Without storage the page looks as the browser does.
  }
}
theme();
// Chosen in TMA Cloud while this page is open.
addEventListener('storage', (e) => e.key === 'tma-prefs' && theme());

function seen() {
  try {
    return localStorage.getItem(KEY) === code;
  } catch {
    return false;
  }
}

function remember() {
  try {
    localStorage.setItem(KEY, code);
  } catch {
    // Without storage the bar shows each time.
  }
}

export default function loading() {
  // Watching the download keeps the browser from storing the compiled code, so a repeat visit goes without.
  if (seen()) return undefined;
  const text = document.createElement('span');
  const bar = document.createElement('progress');
  return {
    onStart() {
      text.textContent = 'Getting the page ready for its first use…';
      status.replaceChildren(text, bar);
    },
    onProgress({ current, total }) {
      if (total) {
        bar.max = total;
        bar.value = current;
      }
    },
    onSuccess: remember,
    onFailure() {
      status.textContent = "The page couldn't be loaded. Check the connection, then reload.";
      status.setAttribute('role', 'alert');
    },
  };
}
