package linkkeys

import (
	"crypto/ecdsa"
	"crypto/elliptic"
	"crypto/rand"
	"crypto/tls"
	"crypto/x509"
	"errors"
	"math/big"
	"reflect"
	"strings"
	"testing"
	"time"

	"github.com/catalystcommunity/csilgen/transports/go"
	rp "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go"
	lkgen "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go/generated"
	"github.com/cloudflare/circl/sign/mldsa/mldsa65"
	"github.com/fxamacker/cbor/v2"
)

func TestParseLinkkeysTXT(t *testing.T) {
	t.Parallel()
	tests := []struct {
		name string
		txt  string
		want map[string]string
	}{
		{"apis", "v=lk1 tcp=idp.example:4987 https=idp.example/api", map[string]string{"v": "lk1", "tcp": "idp.example:4987", "https": "idp.example/api"}},
		{"no-port", "v=lk1 tcp=idp.example", map[string]string{"v": "lk1", "tcp": "idp.example"}},
		{"repeated-key-keeps-first", "v=lk1 tcp=a tcp=b", map[string]string{"v": "lk1", "tcp": "a"}},
		{"not-lk1", "v=spf1 include:_spf.google.com", nil},
		{"junk", "totally unrelated text", nil},
	}
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			if got := parseLinkkeysTXT(tc.txt); !reflect.DeepEqual(got, tc.want) {
				t.Fatalf("parseLinkkeysTXT(%q) = %v, want %v", tc.txt, got, tc.want)
			}
		})
	}
}

func TestEnsurePort(t *testing.T) {
	t.Parallel()
	cases := map[string]string{
		"idp.example":      "idp.example:4987",
		"idp.example:9000": "idp.example:9000",
		"127.0.0.1":        "127.0.0.1:4987",
	}
	for in, want := range cases {
		if got := ensurePort(in, DefaultTCPPort); got != want {
			t.Errorf("ensurePort(%q) = %q, want %q", in, got, want)
		}
	}
}

func TestTCPClient_SignRequest_RoundTrip(t *testing.T) {
	t.Parallel()
	recvd := make(chan *transport.RpcRequest, 1)
	handler := func(req *transport.RpcRequest) transport.HandlerOutcome {
		recvd <- req
		if req.Service != "Rp" || req.Op != "sign-request" {
			return transport.Transport(transport.StatusUnknownServiceOrOp, "bad route")
		}
		if req.Auth == nil || *req.Auth != "secret-key" {
			return transport.Transport(transport.StatusUnauthenticated, "bad auth")
		}
		var in struct {
			CallbackURL string `cbor:"callback_url"`
			Nonce       string `cbor:"nonce"`
		}
		if err := cbor.Unmarshal(req.Payload, &in); err != nil {
			return transport.Transport(transport.StatusInternal, err.Error())
		}
		b, _ := cbor.Marshal(map[string]string{"signed_request": "signed:" + in.CallbackURL + ":" + in.Nonce})
		return transport.Reply("RpSignResponse", b)
	}
	addr, fp := startTestRPCServer(t, handler)

	c, err := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{fp}, APIKey: "secret-key"})
	if err != nil {
		t.Fatalf("NewTCPClient: %v", err)
	}

	got, err := c.SignRequest("https://app/callback", "nonce-123")
	if err != nil {
		t.Fatalf("SignRequest: %v", err)
	}
	if want := "signed:https://app/callback:nonce-123"; got != want {
		t.Fatalf("SignRequest = %q, want %q", got, want)
	}
	req := <-recvd
	if req.Service != "Rp" || req.Op != "sign-request" {
		t.Fatalf("envelope routed to %s/%s, want Rp/sign-request", req.Service, req.Op)
	}
}

func TestTCPClient_SignRequest_ApplicationAndClaims(t *testing.T) {
	t.Parallel()
	got := make(chan lkgen.RpSignRequest, 1)
	addr, fp := startTestRPCServer(t, func(req *transport.RpcRequest) transport.HandlerOutcome {
		var fields map[string]cbor.RawMessage
		if err := cbor.Unmarshal(req.Payload, &fields); err != nil || fields["application_id"] != nil {
			t.Error("sign-request must use the authenticated application account")
		}
		in, err := lkgen.DecodeRpSignRequest(req.Payload)
		if err != nil {
			return transport.Transport(transport.StatusInternal, err.Error())
		}
		got <- in
		b, _ := cbor.Marshal(map[string]string{"signed_request": "ok"})
		return transport.Reply("RpSignResponse", b)
	})
	c, err := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{fp}, APIKey: "k", ApplicationID: "longhouse", RequestedClaims: LonghouseClaimRequest()})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := c.SignRequest("https://app/cb", "n"); err != nil {
		t.Fatalf("SignRequest: %v", err)
	}
	in := <-got
	if in.RequestedClaims == nil || len(in.RequestedClaims.Required) != 1 || in.RequestedClaims.Required[0].ClaimType != "handle" || len(in.RequestedClaims.Optional) != 3 {
		t.Fatalf("requested_claims = %+v", in.RequestedClaims)
	}

	// Without the settings, the fields are absent and the RP defaults apply.
	bare, err := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{fp}, APIKey: "k"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := bare.SignRequest("https://app/cb", "n"); err != nil {
		t.Fatalf("SignRequest: %v", err)
	}
	in = <-got
	if in.RequestedClaims != nil {
		t.Fatalf("bare request sent requested_claims=%v", in.RequestedClaims)
	}
}

func TestTCPClient_VerifyAssertion_RoundTrip(t *testing.T) {
	t.Parallel()
	handler := func(req *transport.RpcRequest) transport.HandlerOutcome {
		var in struct {
			SignedAssertion string `cbor:"signed_assertion"`
			ExpectedDomain  string `cbor:"expected_domain"`
		}
		_ = cbor.Unmarshal(req.Payload, &in)
		name := "Ada"
		issued := time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)
		b, err := lkgen.EncodeRpVerifyResponse(lkgen.RpVerifyResponse{Verified: true, Assertion: lkgen.IdentityAssertion{UserId: "u1", Domain: in.ExpectedDomain, Audience: "rp.example", Nonce: "n1", IssuedAt: issued, ExpiresAt: issued.Add(10 * time.Minute), AuthorizedClaims: []string{"email"}, DisplayName: &name, Application: lkgen.ApplicationRef{ApplicationId: "longhouse"}}})
		if err != nil {
			return transport.Transport(transport.StatusInternal, err.Error())
		}
		return transport.Reply("RpVerifyResponse", b)
	}
	addr, fp := startTestRPCServer(t, handler)
	c, err := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{fp}, APIKey: "k"})
	if err != nil {
		t.Fatalf("NewTCPClient: %v", err)
	}
	a, err := c.VerifyAssertion("signed-blob", "idp.example")
	if err != nil {
		t.Fatalf("VerifyAssertion: %v", err)
	}
	if a.UserID != "u1" || a.Domain != "idp.example" || a.DisplayName != "Ada" {
		t.Fatalf("assertion decoded wrong: %+v", a)
	}
	c.appID = "other"
	if _, err := c.VerifyAssertion("signed-blob", "idp.example"); err == nil {
		t.Fatal("accepted an assertion for another application")
	}

}

func TestTCPClient_VerifyAssertion_RejectedWhenUnverified(t *testing.T) {
	t.Parallel()
	handler := func(req *transport.RpcRequest) transport.HandlerOutcome {
		b, err := lkgen.EncodeRpVerifyResponse(lkgen.RpVerifyResponse{Verified: false})
		if err != nil {
			return transport.Transport(transport.StatusInternal, err.Error())
		}
		return transport.Reply("RpVerifyResponse", b)
	}
	addr, fp := startTestRPCServer(t, handler)
	c, _ := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{fp}})
	if _, err := c.VerifyAssertion("x", "y"); err == nil {
		t.Fatal("expected error when verified=false, got nil")
	}
}

func TestTCPClient_FetchUserInfo_RoundTrip(t *testing.T) {
	t.Parallel()
	handler := func(req *transport.RpcRequest) transport.HandlerOutcome {
		if req.Op != "userinfo-fetch" {
			return transport.Transport(transport.StatusUnknownServiceOrOp, "bad op")
		}
		var in struct {
			Token   string `cbor:"token"`
			APIBase string `cbor:"api_base"`
			Domain  string `cbor:"domain"`
		}
		_ = cbor.Unmarshal(req.Payload, &in)
		if in.APIBase != "https://idp.example" || in.Domain != "idp.example" {
			return transport.Transport(transport.StatusInternal, "unexpected request fields")
		}
		b, err := lkgen.EncodeUserInfo(lkgen.UserInfo{UserId: "u1", Domain: "idp.example", DisplayName: "Ada Lovelace", Claims: []lkgen.Claim{{ClaimId: "c1", ClaimType: "email", ClaimValue: []byte("ada@example.com")}}})
		if err != nil {
			return transport.Transport(transport.StatusInternal, err.Error())
		}
		return transport.Reply("UserInfo", b)
	}
	addr, fp := startTestRPCServer(t, handler)
	c, _ := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{fp}, APIBase: "https://idp.example", Domain: "idp.example"})

	info, err := c.FetchUserInfo("tok", "") // empty domain falls back to client domain
	if err != nil {
		t.Fatalf("FetchUserInfo: %v", err)
	}
	if info.DisplayName != "Ada Lovelace" {
		t.Fatalf("display name = %q", info.DisplayName)
	}
	if len(info.Claims) != 1 || info.Claims[0].ClaimType != "email" || string(info.Claims[0].ClaimValue) != "ada@example.com" {
		t.Fatalf("claims decoded wrong: %+v", info.Claims)
	}
}

func TestTCPClient_UnpinnedServerGetsNoRequest(t *testing.T) {
	t.Parallel()
	addr, _ := startTestRPCServer(t, func(*transport.RpcRequest) transport.HandlerOutcome {
		t.Error("sent a request to a server that is not authenticated")
		return transport.Transport(transport.StatusInternal, "")
	})
	c, err := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{strings.Repeat("0", 64)}, APIKey: "secret"})
	if err != nil {
		t.Fatal(err)
	}
	_, err = c.SignRequest("cb", "n")
	var refused *rp.ChannelBindingError
	if !errors.As(err, &refused) {
		t.Fatalf("got %v, want a refused channel binding", err)
	}
}

// The IDP replaces its keys while Longhouse runs. Longhouse must follow the DNS
// record without a restart, and must not weaken configured pins.
func TestTCPClient_FollowsDNSKeyChange(t *testing.T) {
	t.Parallel()
	addr, fp := startTestRPCServer(t, func(*transport.RpcRequest) transport.HandlerOutcome {
		b, _ := cbor.Marshal(map[string]string{"signed_request": "ok"})
		return transport.Reply("RpSignResponse", b)
	})
	old := strings.Repeat("0", 64)
	published, lookups := old, 0
	c, err := NewTCPClient(TCPConfig{Addr: addr, Fingerprints: []string{old}, Domain: testDomain})
	if err != nil {
		t.Fatal(err)
	}
	c.discover = func(string) ([]string, error) { lookups++; return []string{published}, nil }
	published = fp
	if _, err := c.SignRequest("cb", "n"); err == nil || lookups != 0 {
		t.Fatalf("configured pins were replaced: err=%v lookups=%d", err, lookups)
	}
	// Now use discovered pins, with the old record cached.
	c.fingerprints, c.pinned, published = nil, nil, old
	if _, err := c.SignRequest("cb", "n"); err == nil {
		t.Fatal("accepted a server key that DNS does not list")
	}
	published = fp
	if _, err := c.SignRequest("cb", "n"); err != nil {
		t.Fatalf("did not follow the DNS change: %v", err)
	}
	// A DNS failure keeps the last pins.
	c.resolvedAt = time.Time{}
	c.discover = func(string) ([]string, error) { return nil, errors.New("dns down") }
	if _, err := c.SignRequest("cb", "n"); err != nil {
		t.Fatalf("lost valid pins on a DNS failure: %v", err)
	}
}

// --- test helpers ---

const testDomain = "idp.example"

// startTestRPCServer runs a TLS 1.3 listener that answers Handshake/bind with an
// ML-DSA-65 proof, as a LinkKeys server does, then dispatches each request
// through handler. It returns the address and the fp= value of the domain key.
func startTestRPCServer(t *testing.T, handler func(*transport.RpcRequest) transport.HandlerOutcome) (string, string) {
	t.Helper()
	certKey, err := ecdsa.GenerateKey(elliptic.P256(), rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	tmpl := &x509.Certificate{SerialNumber: big.NewInt(1), NotBefore: time.Now().Add(-time.Hour), NotAfter: time.Now().Add(time.Hour)}
	der, err := x509.CreateCertificate(rand.Reader, tmpl, tmpl, certKey.Public(), certKey)
	if err != nil {
		t.Fatal(err)
	}
	domainKey, domainPrivate, err := mldsa65.GenerateKey(rand.Reader)
	if err != nil {
		t.Fatal(err)
	}
	pub := domainKey.Bytes()
	ln, err := tls.Listen("tcp", "127.0.0.1:0", &tls.Config{MinVersion: tls.VersionTLS13, Certificates: []tls.Certificate{{Certificate: [][]byte{der}, PrivateKey: certKey}}})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = ln.Close() })
	serve := func(conn *tls.Conn) {
		defer conn.Close()
		if conn.Handshake() != nil {
			return
		}
		state := conn.ConnectionState()
		exporter, err := state.ExportKeyingMaterial(rp.ChannelBindingExporterLabel, nil, rp.ChannelBindingExporterLen)
		if err != nil {
			return
		}
		bound := false
		srv := transport.NewRpcServer(transport.NewStreamCarrier(conn))
		for {
			served, err := srv.ServeOne(func(req *transport.RpcRequest) transport.HandlerOutcome {
				if bound {
					return handler(req)
				}
				if req.Service != "Handshake" || req.Op != "bind" {
					return transport.Transport(transport.StatusUnauthenticated, "not bound")
				}
				signature := make([]byte, mldsa65.SignatureSize)
				payload := rp.BindingPayload(testDomain, lkgen.ChannelBindingRoleServer, exporter)
				if err := mldsa65.SignTo(domainPrivate, payload, nil, true, signature); err != nil {
					return transport.Transport(transport.StatusInternal, err.Error())
				}
				body, err := lkgen.EncodeChannelBindResponse(lkgen.ChannelBindResponse{ServerProof: lkgen.ChannelBindingProof{
					Domain: testDomain, Role: lkgen.ChannelBindingRoleServer, Algorithm: rp.AlgorithmMlDsa65, PublicKey: pub, Signature: signature}})
				if err != nil {
					return transport.Transport(transport.StatusInternal, err.Error())
				}
				bound = true
				return transport.Reply("ChannelBindResponse", body)
			})
			if err != nil || !served {
				return
			}
		}
	}
	go func() {
		for {
			conn, err := ln.Accept()
			if err != nil {
				return
			}
			go serve(conn.(*tls.Conn))
		}
	}()
	return ln.Addr().String(), rp.Fingerprint(pub)
}
