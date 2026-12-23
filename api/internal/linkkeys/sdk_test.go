package linkkeys

import (
	"context"
	"testing"

	"github.com/catalystcommunity/csilgen/transports/go"
	lk "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go/generated"
)

func TestPinnedSDKTransportRequiresPinnedDomainKey(t *testing.T) {
	address, pin := startTestRPCServer(t, func(req *transport.RpcRequest) transport.HandlerOutcome {
		if req.Service != "Account" || req.Op != "get-my-info" || req.Auth == nil || *req.Auth != "test-api-key" {
			t.Error("wrong service or credential")
		}
		body, err := lk.EncodeGetMyInfoResponse(lk.GetMyInfoResponse{User: lk.AdminUser{Id: "app-account", DisplayName: "Longhouse App", IsActive: true, Kind: lk.AccountKindApplication}})
		if err != nil {
			return transport.Transport(transport.StatusInternal, err.Error())
		}
		return transport.Reply("GetMyInfoResponse", body)
	})
	for _, badPin := range []bool{false, true} {
		selected := pin
		if badPin {
			selected = "0000000000000000000000000000000000000000000000000000000000000000"
		}
		client, err := NewPinnedTransport(TCPConfig{Addr: address, Fingerprints: []string{"", selected}, APIKey: "test-api-key"})
		if err != nil {
			t.Fatal(err)
		}
		info, err := lk.NewAccountClient(client).GetMyInfo(context.Background(), lk.EmptyRequest{})
		if badPin {
			if err == nil {
				t.Fatal("incorrect pin accepted")
			}
			continue
		}
		if err != nil || info.User.Id != "app-account" {
			t.Fatalf("account lookup: %v", err)
		}
	}
	if _, err := NewPinnedTransport(TCPConfig{Addr: address}); err == nil {
		t.Fatal("transport without pins accepted")
	}
}
