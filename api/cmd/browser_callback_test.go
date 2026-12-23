package cmd

import (
	"net/http"
	"net/http/httptest"
	"net/url"
	"strings"
	"testing"

	"github.com/catalystcommunity/longhouse/api/internal/csilservices"
	"github.com/catalystcommunity/longhouse/api/internal/linkkeys"
)

type callbackPKI struct{ decrypted string }

func (*callbackPKI) SignRequest(_, _ string) (string, error) { return `signed"<>`, nil }
func (p *callbackPKI) DecryptToken(token string) (string, error) {
	p.decrypted = token
	return "assertion", nil
}
func (*callbackPKI) VerifyAssertion(string, string) (*linkkeys.Assertion, error) {
	return &linkkeys.Assertion{Domain: "home.example", Nonce: "another sign-in"}, nil
}

func TestBrowserLoginPostsBothWays(t *testing.T) {
	pki := &callbackPKI{}
	svc := &csilservices.AuthService{PKI: pki, JWTSecret: []byte("secret"), IDPDomain: "home.example", IDPURL: "https://idp.example", CallbackURL: "https://app.example/api/v1/auth/callback"}

	start := httptest.NewRecorder()
	browserAuthStartHandler(svc).ServeHTTP(start, httptest.NewRequest(http.MethodGet, "/api/v1/auth/start", nil))
	page := start.Body.String()
	if start.Code != http.StatusOK || !strings.Contains(page, `method="post"`) || !strings.Contains(page, `action="https://idp.example/auth/authorize"`) || strings.Contains(page, `signed"<>`) {
		t.Fatalf("start page %d: %s", start.Code, page)
	}
	cookies := start.Result().Cookies()
	if len(cookies) != 1 {
		t.Fatalf("cookies %v", cookies)
	}

	callback := func(body string, cookie *http.Cookie) *httptest.ResponseRecorder {
		r := httptest.NewRequest(http.MethodPost, "/api/v1/auth/callback", strings.NewReader(body))
		r.Header.Set("Content-Type", "application/x-www-form-urlencoded")
		if cookie != nil {
			r.AddCookie(cookie)
		}
		w := httptest.NewRecorder()
		browserAuthCallbackHandler(svc).ServeHTTP(w, r)
		return w
	}
	sealed := url.Values{"encrypted_token": {"sealed+/="}}.Encode()
	for _, tc := range []struct {
		name, body, want string
		cookie           *http.Cookie
		decrypted        string
	}{
		{"no token", "", "/auth/callback?error=token", cookies[0], ""},
		{"another browser", sealed, "/auth/callback?error=rejected", nil, ""},
		{"another sign-in", sealed, "/auth/callback?error=rejected", cookies[0], "sealed+/="},
	} {
		pki.decrypted = ""
		w := callback(tc.body, tc.cookie)
		if w.Code != http.StatusSeeOther || w.Header().Get("Location") != tc.want || pki.decrypted != tc.decrypted {
			t.Errorf("%s: %d %s decrypted=%q", tc.name, w.Code, w.Header().Get("Location"), pki.decrypted)
		}
	}
}
