import { beforeEach, describe, expect, it, vi } from 'vitest';
import { render, waitFor } from '~/ui/testing';
import { completeBrowserLogin } from '~/lib/session';
import { navigation } from '~/ui/router';
import { submitLoginForm } from '~/lib/loginForm';
import { AuthCallback } from './AuthCallback';

vi.mock('~/lib/session', () => ({ completeBrowserLogin: vi.fn(), takeAuthReturnTo: () => '/tasks' }));
beforeEach(() => { vi.clearAllMocks(); navigation()('/auth/callback'); });

describe('sign-in callback', () => {
  it('trades the session cookie and opens the saved route', async () => {
    vi.mocked(completeBrowserLogin).mockResolvedValue();
    render(AuthCallback);
    await waitFor(() => expect(window.location.pathname).toBe('/tasks'));
    expect(completeBrowserLogin).toHaveBeenCalledTimes(1);
  });

  it('shows the api failure and does not use an older session', async () => {
    navigation()('/auth/callback?error=domain');
    const screen = render(AuthCallback);
    await waitFor(() => expect(screen.getByText("You can't sign in with that domain.")).toBeTruthy());
    expect(completeBrowserLogin).not.toHaveBeenCalled();
  });
});

describe('sign-in form', () => {
  it('posts the signed request and username to the identity provider', () => {
    let sent: HTMLFormElement | undefined;
    const submit = vi.spyOn(HTMLFormElement.prototype, 'submit').mockImplementation(function (this: HTMLFormElement) { sent = this; });
    submitLoginForm({ actionUrl: 'https://idp.example/auth/authorize', signedRequest: 'signed', username: 'foo' });
    submit.mockRestore();
    expect([sent!.method, sent!.action]).toEqual(['post', 'https://idp.example/auth/authorize']);
    expect(Object.fromEntries(new FormData(sent!))).toEqual({ signed_request: 'signed', username: 'foo' });
    sent!.remove();
  });
});
