// Runs before the page is drawn: the theme picked on an earlier visit, so that it does not flash.
{
  const root = document.documentElement;
  root.classList.add("js");
  try {
    const saved = localStorage.getItem("kanso-site-theme");
    if (saved && /^[a-z]+$/.test(saved)) root.dataset.theme = saved;
  } catch {
    // No storage: the page opens in Kanso's own theme
  }
}
