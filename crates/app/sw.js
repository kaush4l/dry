// What a browser runs for dry while its page is closed: it shows a notice the
// computer sent (src/serve/push.rs), and opens the instance it is about. It
// keeps no files and answers no requests: the page always comes from the computer.
addEventListener("install", () => skipWaiting());
addEventListener("activate", (event) => event.waitUntil(clients.claim()));

addEventListener("push", (event) => {
  let said = {};
  try { said = event.data.json(); } catch {}
  // (A browser takes the leave away from a page that is sent something and shows nothing.)
  event.waitUntil(registration.showNotification(said.title || "dry", { body: said.body || "", tag: said.id || "dry", renotify: true, icon: "icon-180.png", data: { id: said.id } }));
});

addEventListener("notificationclick", (event) => {
  event.notification.close();
  const id = event.notification.data?.id ?? "";
  event.waitUntil((async () => {
    const [open] = await clients.matchAll({ type: "window", includeUncontrolled: true });
    if (!open) return clients.openWindow("./#open=" + encodeURIComponent(id));
    await open.focus();
    open.postMessage({ open: id });
  })());
});
