// Shows how much of the app has come while it is fetched: on a slow line that takes most of a minute, and a
// line that never changes looks as if nothing goes on. Trunk's loader calls this with the bytes read so far
// and the file's whole size, both unpacked, so the share is right also where the file travels packed.
export default function loading(line = document.getElementById("loading-how")) {
  const say = (words) => { if (line) line.textContent = words; };
  let shown = -1;
  return {
    onProgress: ({ current, total }) => {
      const share = total > 0 ? Math.min(100, Math.floor((100 * current) / total)) : 0;
      if (share === shown) return;
      shown = share;
      say(share < 100 ? `Loading the app: ${share}% has come. It is about 10 MB the first time.` : "The app has come. Starting it.");
    },
    // The loader keeps a failure to itself once it is told how far it is: thrown again, the page tells of it.
    onFailure: (reason) => { throw reason; },
  };
}
