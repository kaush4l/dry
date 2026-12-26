// One request to the computer that served this page, for board.rs: gives [status, text].
export async function ask(method, path, token, body, milliseconds) {
  const headers = { authorization: `Bearer ${token}` };
  if (body !== undefined) headers["content-type"] = "application/json";
  const answer = await fetch(path, { method, headers, body, redirect: "error", cache: "no-store", signal: AbortSignal.timeout(milliseconds) });
  return [answer.status, await answer.text()];
}
