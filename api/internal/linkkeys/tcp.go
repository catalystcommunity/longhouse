// CSIL-RPC/TCP transport for the linkkeys RP service.
//
// This is the non-browser path: instead of POSTing JSON to an HTTP RP PKI
// sidecar (see client.go), we dial linkkeys' canonical CSIL-RPC endpoint over
// TCP+TLS and speak the same envelope the SPA already uses. It implements the
// same csilservices.PKIClient surface (SignRequest/DecryptToken/
// VerifyAssertion) so the auth service is transport-agnostic, plus the
// userinfo-fetch op (FetchUserInfo) the HTTP shim never exposed.
//
// The regular-RP SDK owns the connection: TLS 1.3 with hybrid post-quantum key
// exchange, then Handshake/bind. The TLS certificate carries no trust. The
// server proves its domain with a signature over the TLS exporter, by a key in
// the domain's DNS fp= set.
package linkkeys

import (
	"context"
	"errors"
	"fmt"
	"net"
	"slices"
	"strings"
	"sync"
	"time"

	rp "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go"
	lk "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go/generated"
)

// DefaultTCPPort is linkkeys' default CSIL-RPC/TCP port (liblinkkeys::dns::
// DEFAULT_TCP_PORT). Used when a discovered or configured endpoint omits one.
const DefaultTCPPort = "4987"

// pinRefreshInterval is the maximum age of DNS-discovered fingerprints. The
// IDP changes its fp= set when it replaces its keys, so a pin set must not
// last for the life of the process.
const pinRefreshInterval = 5 * time.Minute

// TCPConfig configures a TCPClient. Addr and Fingerprints are optional: when
// empty they are discovered from DNS off Domain (the IDP identity domain) via
// the _linkkeys_apis / _linkkeys TXT records linkkeys publishes.
type TCPConfig struct {
	Domain       string   // IDP/user identity domain (audience for userinfo, DNS discovery root)
	APIBase      string   // IDP https API base (userinfo-fetch api_base; self-call detection)
	APIKey       string   // RP API key, presented in the envelope auth field
	Addr         string   // optional host:port override (else DNS-discovered)
	Fingerprints []string // optional fp= pins of the server domain signing keys (else DNS-discovered)
	// ApplicationID is the expected application in a verified assertion.
	ApplicationID string
	// RequestedClaims is the claim request sent with Rp/sign-request. Nil: the
	// RP uses its RP_CLAIMS_CONFIG (an empty request when that is not set).
	RequestedClaims *lk.ClaimRequest
	DialTimeout     time.Duration
	IOTimeout       time.Duration
}

// TCPClient speaks CSIL-RPC to linkkeys' Rp service over TCP+TLS. It is safe
// for concurrent use: each call opens, uses, and closes its own connection
// (logins are infrequent, so a per-call dial keeps the client stateless and
// avoids managing idle/half-open pooled sockets).
type TCPClient struct {
	addr         string
	fingerprints []string // configured pins; empty means discover from DNS
	discover     func(domain string) ([]string, error)
	apiKey       string
	apiBase      string
	domain       string
	appID        string
	claims       *lk.ClaimRequest
	timeout      time.Duration

	mu         sync.Mutex
	pinned     *rp.PinnedRpcTransport // built from pins
	pins       []string
	resolvedAt time.Time
}

// LonghouseClaimRequest is the claim request of the Longhouse application.
// handle is required: Longhouse shows people to each other by handle. The
// other claims are optional; a member without them signs in as usual.
func LonghouseClaimRequest() *lk.ClaimRequest {
	return &lk.ClaimRequest{
		Required: []lk.RequestedClaim{{ClaimType: "handle", Datatype: lk.ClaimValueTypeText}},
		Optional: []lk.RequestedClaim{
			{ClaimType: "email", Datatype: lk.ClaimValueTypeEmail},
			{ClaimType: "display_name", Datatype: lk.ClaimValueTypeText},
			{ClaimType: "avatar_url", Datatype: lk.ClaimValueTypeUrl},
		},
	}
}

// UserInfo is linkkeys' Rp.userinfo-fetch / Identity UserInfo response: the
// identity plus the claims released for this RP. Richer than an assertion,
// which only carries a display name.
type UserInfo struct {
	UserID      string  `cbor:"user_id"`
	Domain      string  `cbor:"domain"`
	DisplayName string  `cbor:"display_name"`
	Claims      []Claim `cbor:"claims"`
}

// Claim is one released claim. We decode the addressable fields; signatures and
// other metadata on the wire are ignored.
type Claim struct {
	ClaimID    string `cbor:"claim_id"`
	ClaimType  string `cbor:"claim_type"`
	ClaimValue []byte `cbor:"claim_value"`
}

// ClaimValues flattens the released claims into a claim_type → value map. Claim
// values are opaque bytes on the wire; the well-known identity claims
// (display_name, email, avatar_url, handle, website, ...) are UTF-8 text, so we
// expose them as strings. Returns nil when no claims were released. The linkkeys
// server already scopes Claims to the authorized set, so every entry here is one
// the user/policy actually granted.
func (u *UserInfo) ClaimValues() map[string]string {
	if u == nil || len(u.Claims) == 0 {
		return nil
	}
	out := make(map[string]string, len(u.Claims))
	for _, c := range u.Claims {
		if c.ClaimType == "" {
			continue
		}
		out[c.ClaimType] = string(c.ClaimValue)
	}
	return out
}

// NewTCPClient builds a TCPClient, resolving the endpoint and pin set from DNS
// when not supplied explicitly. DNS discovery is skipped entirely when both
// Addr and Fingerprints are provided, which is how dev clusters with no
// published records still connect.
func NewTCPClient(cfg TCPConfig) (*TCPClient, error) {
	dialTimeout := cfg.DialTimeout
	if dialTimeout <= 0 {
		dialTimeout = 10 * time.Second
	}
	ioTimeout := cfg.IOTimeout
	if ioTimeout <= 0 {
		ioTimeout = 15 * time.Second
	}

	addr := strings.TrimSpace(cfg.Addr)
	if addr == "" {
		if cfg.Domain == "" {
			return nil, fmt.Errorf("linkkeys tcp: no addr and no domain to discover from")
		}
		discovered, err := discoverEndpoint(cfg.Domain)
		if err != nil {
			return nil, fmt.Errorf("linkkeys tcp: endpoint discovery for %q: %w", cfg.Domain, err)
		}
		addr = discovered
	}
	addr = ensurePort(addr, DefaultTCPPort)
	if _, _, err := net.SplitHostPort(addr); err != nil {
		return nil, fmt.Errorf("linkkeys tcp: bad addr %q: %w", addr, err)
	}

	c := &TCPClient{
		addr:         addr,
		fingerprints: normalizeFingerprints(cfg.Fingerprints),
		discover:     discoverFingerprints,
		apiKey:       cfg.APIKey,
		apiBase:      cfg.APIBase,
		domain:       cfg.Domain,
		appID:        strings.TrimSpace(cfg.ApplicationID),
		claims:       cfg.RequestedClaims,
		timeout:      dialTimeout + ioTimeout,
	}
	if len(c.fingerprints) == 0 && c.domain == "" {
		return nil, fmt.Errorf("linkkeys tcp: no fingerprints and no domain to discover from (set LONGHOUSE_LINKKEYS_TCP_FINGERPRINTS)")
	}
	if _, err := c.transport(false); err != nil {
		return nil, err
	}
	return c, nil
}

// transport returns the SDK transport for the current pin set. It reads DNS
// again when the discovered pins are old, or when refresh is set. If that read
// fails, the previous pins stay in use: they are still a valid trust anchor.
func (c *TCPClient) transport(refresh bool) (*rp.PinnedRpcTransport, error) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.pinned != nil && (len(c.fingerprints) > 0 || (!refresh && time.Since(c.resolvedAt) < pinRefreshInterval)) {
		return c.pinned, nil
	}
	pins, domain := c.fingerprints, ""
	if len(pins) == 0 {
		discovered, err := c.discover(c.domain)
		if err != nil {
			if c.pinned != nil {
				return c.pinned, nil
			}
			return nil, fmt.Errorf("linkkeys tcp: fingerprint discovery for %q: %w", c.domain, err)
		}
		pins, domain = discovered, c.domain
		c.resolvedAt = time.Now()
		if c.pinned != nil && slices.Equal(pins, c.pins) {
			return c.pinned, nil
		}
	}
	pinned, err := rp.NewPinnedRpcTransport(rp.PinnedRpcTransportOptions{
		TCPAddress: c.addr, Fingerprints: pins, Domain: domain, APIKey: c.apiKey, RequestTimeout: c.timeout,
	})
	if err != nil {
		return nil, fmt.Errorf("linkkeys tcp: %w", err)
	}
	c.pinned, c.pins = pinned, pins
	return pinned, nil
}

// SignRequest uses the application account associated with the API key.
func (c *TCPClient) SignRequest(callbackURL, nonce string) (string, error) {
	out, err := lk.NewRpClient(c).SignRequest(context.Background(), lk.RpSignRequest{CallbackUrl: callbackURL, Nonce: nonce, RequestedClaims: c.claims})
	return out.SignedRequest, err
}

func (c *TCPClient) DecryptToken(encryptedToken string) (string, error) {
	out, err := lk.NewRpClient(c).DecryptToken(context.Background(), lk.RpDecryptRequest{EncryptedToken: encryptedToken})
	return out.SignedAssertion, err
}

func (c *TCPClient) VerifyAssertion(signedAssertion, expectedDomain string) (*Assertion, error) {
	out, err := lk.NewRpClient(c).VerifyAssertion(context.Background(), lk.RpVerifyRequest{SignedAssertion: signedAssertion, ExpectedDomain: expectedDomain})
	if err != nil {
		return nil, err
	}
	if !out.Verified {
		return nil, fmt.Errorf("linkkeys: assertion rejected by RP")
	}
	a := out.Assertion
	if c.appID != "" && a.Application.ApplicationId != c.appID {
		return nil, fmt.Errorf("linkkeys: assertion names another application")
	}
	result := &Assertion{UserID: a.UserId, Domain: a.Domain, Audience: a.Audience, Nonce: a.Nonce, IssuedAt: a.IssuedAt.Format(time.RFC3339Nano), ExpiresAt: a.ExpiresAt.Format(time.RFC3339Nano), AuthorizedClaims: a.AuthorizedClaims}
	if a.DisplayName != nil {
		result.DisplayName = *a.DisplayName
	}
	return result, nil
}

func (c *TCPClient) FetchUserInfo(token, domain string) (*UserInfo, error) {
	if domain == "" {
		domain = c.domain
	}
	out, err := lk.NewRpClient(c).UserinfoFetch(context.Background(), lk.RpUserInfoRequest{Token: token, Domain: domain, ApiBase: c.apiBase})
	if err != nil {
		return nil, err
	}
	result := &UserInfo{UserID: out.UserId, Domain: out.Domain, DisplayName: out.DisplayName}
	for _, claim := range out.Claims {
		result.Claims = append(result.Claims, Claim{ClaimID: claim.ClaimId, ClaimType: claim.ClaimType, ClaimValue: claim.ClaimValue})
	}
	return result, nil
}

func (c *TCPClient) Call(ctx context.Context, service, op string, payload []byte) ([]byte, error) {
	reply, err := c.CallReply(ctx, service, op, payload)
	return reply.Payload, err
}

// CallReply sends one request on a new channel-bound connection. When the
// server proves a key that is not pinned, it reads the pins from DNS and tries
// once more. This is safe: a refused binding sends no request.
func (c *TCPClient) CallReply(ctx context.Context, service, op string, payload []byte) (lk.WireReply, error) {
	pinned, err := c.transport(false)
	if err != nil {
		return lk.WireReply{}, err
	}
	reply, err := pinned.CallReply(ctx, service, op, payload)
	var refused *rp.ChannelBindingError
	if errors.As(err, &refused) {
		fresh, refreshErr := c.transport(true)
		if refreshErr == nil && fresh != pinned {
			reply, err = fresh.CallReply(ctx, service, op, payload)
		}
	}
	if err != nil {
		return lk.WireReply{}, fmt.Errorf("linkkeys tcp: %s/%s: %w", service, op, err)
	}
	return reply, nil
}

// discoverEndpoint reads _linkkeys_apis.<domain> TXT and returns the tcp=
// host[:port] linkkeys advertises for CSIL-RPC clients.
func discoverEndpoint(domain string) (string, error) {
	txts, err := net.LookupTXT("_linkkeys_apis." + domain)
	if err != nil {
		return "", err
	}
	for _, txt := range txts {
		fields := parseLinkkeysTXT(txt)
		if fields == nil {
			continue
		}
		if tcp := fields["tcp"]; tcp != "" {
			return tcp, nil
		}
	}
	return "", fmt.Errorf("no tcp= endpoint in _linkkeys_apis.%s TXT", domain)
}

// discoverFingerprints reads _linkkeys.<domain> TXT and returns the published
// fp= signing-key fingerprints (the trust anchor).
func discoverFingerprints(domain string) ([]string, error) {
	txts, err := net.LookupTXT("_linkkeys." + domain)
	if err != nil {
		return nil, err
	}
	for _, txt := range txts {
		if !strings.Contains(txt, "v=lk1") {
			continue
		}
		var fps []string
		for _, tok := range strings.Fields(txt) {
			if v, ok := strings.CutPrefix(tok, "fp="); ok && v != "" {
				fps = append(fps, strings.ToLower(v))
			}
		}
		if len(fps) > 0 {
			return fps, nil
		}
	}
	return nil, fmt.Errorf("no fp= fingerprints in _linkkeys.%s TXT", domain)
}

// parseLinkkeysTXT parses a `v=lk1 k=v k=v` linkkeys TXT record into a map,
// returning nil for records that aren't lk1. Repeated keys keep the first.
func parseLinkkeysTXT(txt string) map[string]string {
	if !strings.Contains(txt, "v=lk1") {
		return nil
	}
	out := map[string]string{}
	for _, tok := range strings.Fields(txt) {
		k, v, ok := strings.Cut(tok, "=")
		if !ok {
			continue
		}
		if _, exists := out[k]; !exists {
			out[k] = v
		}
	}
	return out
}

// ensurePort appends :defaultPort to a host that lacks one.
func ensurePort(addr, defaultPort string) string {
	if _, _, err := net.SplitHostPort(addr); err == nil {
		return addr
	}
	return net.JoinHostPort(addr, defaultPort)
}

func normalizeFingerprints(in []string) []string {
	var out []string
	for _, fp := range in {
		fp = strings.ToLower(strings.TrimSpace(fp))
		if fp != "" {
			out = append(out, fp)
		}
	}
	return out
}
