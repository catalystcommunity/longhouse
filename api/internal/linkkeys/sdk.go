package linkkeys

import lk "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go/generated"

// NewPinnedTransport uses the same endpoint and fingerprint discovery as login.
func NewPinnedTransport(cfg TCPConfig) (lk.Transport, error) {
	c, err := NewTCPClient(cfg)
	if err != nil {
		return nil, err
	}
	return c, nil
}
