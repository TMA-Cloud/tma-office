// Shows how much of the page's code has arrived, the first time a browser downloads it.

const status = document.getElementById('status');
// Named after its contents, so a new version counts as not seen.
const code = document.querySelector('link[rel="preload"][as="fetch"]')?.href;
const KEY = `tma-office.loaded.${location.pathname}`;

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
