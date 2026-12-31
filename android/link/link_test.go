package link

import (
	"encoding/json"
	"net"
	"os"
	"runtime/pprof"
	"strings"
	"testing"
	"time"
)

func TestOnlyTailscalesPageIsOpened(t *testing.T) {
	for page, good := range map[string]bool{
		"https://login.tailscale.com/a/0123ab":                      true,
		"https://login.tailscale.com/":                              false,
		"https://login.tailscale.com.evil.example/a/1":              false,
		"http://login.tailscale.com/a/1":                            false,
		"https://login.tailscale.com/a/1?next=https://evil.example": false,
		"intent://login.tailscale.com/a/1":                          false,
	} {
		if isSignIn(page) != good {
			t.Error(page)
		}
	}
}

func TestOnlyOurCodes(t *testing.T) {
	secret := strings.Repeat("aB3_-", 9)[:43]
	for code, home := range map[string]string{
		"https://home.tail1.ts.net/#p=" + secret:              "home.tail1.ts.net",
		"https://home.tail1.ts.net/#p=" + secret + "x":        "",
		"http://home.tail1.ts.net/#p=" + secret:               "",
		"https://home.tail1.ts.net.evil.example/#p=" + secret: "",
		"https://evil.example/#p=" + secret:                   "",
		"https://me@home.tail1.ts.net/#p=" + secret:           "",
		"https://home.tail1.ts.net:444/#p=" + secret:          "",
	} {
		if Home(code) != home {
			t.Error(code)
		}
	}
}

func TestInterfacesOfThePhone(t *testing.T) {
	all, err := interfaces(`[{"name":"wlan0","index":3,"mtu":1500,"up":true,"multicast":true,"addresses":["192.0.2.7/24","fe80::1%wlan0/64","nonsense"]},{"name":"lo","index":1,"up":true,"loopback":true,"addresses":[]}]`)
	if err != nil || len(all) != 2 || len(all[0].AltAddrs) != 2 || all[0].AltAddrs[0].String() != "192.0.2.7/24" || !all[0].IsUp() || !all[1].IsLoopback() {
		t.Fatal(all, err)
	}
}

type memory struct{ kept map[string]string }

func (m memory) Load(name string) string      { return m.kept[name] }
func (m memory) Save(name, value string) bool { m.kept[name] = value; return true }

// As the phone does it.
func (m memory) Interfaces() string {
	all := []map[string]any{}
	own, _ := net.Interfaces()
	for _, one := range own {
		addresses, _ := one.Addrs()
		texts := []string{}
		for _, address := range addresses {
			texts = append(texts, address.String())
		}
		all = append(all, map[string]any{"name": one.Name, "index": one.Index, "mtu": one.MTU, "addresses": texts,
			"up": one.Flags&net.FlagUp != 0, "loopback": one.Flags&net.FlagLoopback != 0, "multicast": one.Flags&net.FlagMulticast != 0})
	}
	text, _ := json.Marshal(all)
	return string(text)
}

// With a stand-in for Tailscale's server; see tests/android/test.sh.
func TestThroughAPrivateNetwork(t *testing.T) {
	control = os.Getenv("LINK_CONTROL")
	if control == "" {
		t.Skip("no server given")
	}
	logs = t.Logf
	phone := memory{map[string]string{}}
	folder := t.TempDir()
	if err := Start(phone, folder); err != nil {
		t.Fatal(err)
	}
	wait := func(stage string) state {
		for range 150 {
			if now := look(); now.Stage == stage && (stage != "sign-in" || now.Page != "") && (stage != "connected" || len(now.Devices) > 0) {
				return now
			}
			time.Sleep(200 * time.Millisecond)
		}
		if os.Getenv("LINK_DUMP") != "" {
			pprof.Lookup("goroutine").WriteTo(os.Stdout, 2)
		}
		t.Fatalf("never %s: %+v", stage, look())
		return state{}
	}
	page := wait("sign-in").Page
	os.WriteFile("/work/id", []byte(page[strings.LastIndex(page, "/")+1:]), 0o600)
	now := wait("connected")
	home := check(now.Devices[0].Host, "http")
	text, _ := json.Marshal(home)
	t.Logf("%+v %s", now, text)
	if !home.Home || !home.TunnelSafe {
		t.Error("the page wasn't reached safely")
	}
	// A name that the private network doesn't know is never looked up elsewhere.
	if far := check("example.com", "http"); far.Reached || !strings.Contains(far.Why, "not in the private network") {
		t.Errorf("%+v", far)
	}
	// After a restart it is still signed in.
	Stop()
	if Start(phone, folder) != nil || !check(wait("connected").Devices[0].Host, "http").Home {
		t.Error("not after a restart")
	}
	entries, _ := os.ReadDir(folder)
	for _, one := range entries {
		text, _ := os.ReadFile(folder + "/" + one.Name())
		if strings.Contains(string(text), "privkey") {
			t.Error("a key is in", one.Name())
		}
		t.Log("on the disk:", one.Name())
	}
	if SignOut() != nil || look().Stage != "off" {
		t.Error("couldn't sign out")
	}
}
func (m memory) Way() string { return "" }
