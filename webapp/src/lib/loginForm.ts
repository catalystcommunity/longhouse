import type { BeginBrowserLoginResponse } from "@longhouse/client";

/** Send the browser to the identity provider with a form POST. The signed
 *  request is too large for a URL. */
export function submitLoginForm(login: BeginBrowserLoginResponse): void {
  const form = document.createElement("form");
  form.method = "post";
  form.action = login.actionUrl;
  form.hidden = true;
  const fields: Record<string, string | undefined> = {
    signed_request: login.signedRequest,
    username: login.username,
  };
  for (const [name, value] of Object.entries(fields)) {
    if (value === undefined) continue;
    const input = document.createElement("input");
    input.type = "hidden";
    input.name = name;
    input.value = value;
    form.append(input);
  }
  document.body.append(form);
  form.submit();
}
