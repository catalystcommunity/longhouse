import { cell, afterMount } from "~/ui/state";
import { When, el, live } from "~/ui/dom";
import { navigation, searchState } from "~/ui/router";
/**
 * /auth/callback: the last step of a browser sign-in. The IDP posts the sealed
 * token to the api, which completes the sign-in, sets the httpOnly session
 * cookie, and sends the browser here. This page trades the cookie for a bearer
 * and opens the app. No token is in a URL.
 */
import { completeBrowserLogin, takeAuthReturnTo } from "~/lib/session";

const ERRORS: Record<string, string> = {
    token: "The identity provider didn't return a token.",
    rejected: "The sign-in expired or could not be verified. Start again.",
    domain: "You can't sign in with that domain.",
};
const SERVICE_ERROR = "Could not complete the sign-in. Try again.";

export const AuthCallback = () => {
    const [params] = searchState();
    const navigate = navigation();
    const [error, setError] = cell<string | null>(null);
    afterMount(async () => {
        const code = params.error;
        if (typeof code === "string") {
            setError(ERRORS[code] ?? SERVICE_ERROR);
            return;
        }
        try {
            await completeBrowserLogin();
            navigate(takeAuthReturnTo(), { replace: true });
        }
        catch (e) {
            setError(e instanceof Error ? e.message : String(e));
        }
    });
    return (el("section", {
        "class": "auth-callback reveal d1",
        get children() {
            return When({
                get "when"() {
                    return error();
                },
                get "fallback"() {
                    return el("div", {
                        "class": "auth-callback-card",
                        get children() {
                            return [
                                el("div", {
                                    "class": "spinner",
                                    "aria-hidden": "true"
                                }),
                                el("p", {
                                    get children() {
                                        return "Signing you in\u2026";
                                    }
                                })
                            ];
                        }
                    });
                },
                children: (message) => (el("div", {
                    "class": "auth-callback-card",
                    get children() {
                        return [
                            el("h1", {
                                get children() {
                                    return "Sign-in failed";
                                }
                            }),
                            el("p", {
                                "class": "err",
                                get children() {
                                    return live(() => message());
                                }
                            }),
                            el("a", {
                                "class": "btn btn-primary",
                                "href": "/sign-in",
                                get children() {
                                    return "Try again";
                                }
                            })
                        ];
                    }
                }))
            });
        }
    }));
};
