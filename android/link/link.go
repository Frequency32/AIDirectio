// Package link is Tailscale inside the app. Only what the app itself sends goes through it: it opens no VPN, so the
// phone's other apps never notice it, and the phone's one place for a VPN stays free.
package link

import (
	"bufio"
	"context"
	"crypto/tls"
	"encoding/base64"
	"encoding/json"
	"errors"
	"io"
	"net"
	"net/http"
	"net/netip"
	"net/url"
	"os"
	"regexp"
	"sort"
	"strings"
	"sync"
	"time"

	"tailscale.com/envknob"
	"tailscale.com/ipn"
	"tailscale.com/ipn/ipnstate"
	"tailscale.com/net/netmon"
	"tailscale.com/tsnet"
)

// Phone is what only Android can do.
type Phone interface {
	// Interfaces lists the network interfaces as JSON. Android doesn't let Go look for itself.
	Interfaces() string
	// Way is the network in use now, such as wlan0.
	Way() string
	// Load gives a kept value, or nothing. Save keeps one, locked by the phone's own key store.
	Load(name string) string
	Save(name string, value string) bool
}

// How Tailscale names a connection that uses ML-KEM-768 as well.
const quantumSafe = "wg-v1-ts-pqh-v1"

const signIn = "https://login.tailscale.com/"

var (
	mu     sync.Mutex
	server *tsnet.Server
	// Set by tests only.
	control string
	logs    func(string, ...any)
)

type store struct{ phone Phone }

func (s store) ReadState(id ipn.StateKey) ([]byte, error) {
	text := s.phone.Load(string(id))
	if text == "" {
		return nil, ipn.ErrStateNotExist
	}
	return base64.StdEncoding.DecodeString(text)
}

func (s store) WriteState(id ipn.StateKey, value []byte) error {
	if !s.phone.Save(string(id), base64.StdEncoding.EncodeToString(value)) {
		return errors.New("the phone couldn't keep it")
	}
	return nil
}

// Start brings Tailscale up. `folder` is for what isn't secret.
func Start(phone Phone, folder string) error {
	mu.Lock()
	defer mu.Unlock()
	if server != nil {
		return nil
	}
	// Tailscale would otherwise send its log to its makers.
	envknob.SetNoLogsNoSupport()
	// Android has none of the folders that Tailscale looks for elsewhere, and it gives up without one.
	for _, name := range []string{"TS_LOGS_DIR", "HOME", "TMPDIR"} {
		os.Setenv(name, folder)
	}
	// If Tailscale hears of it only later, that looks like a change, and it drops the connection it is just making.
	updateRoute(phone.Way())
	netmon.RegisterInterfaceGetter(func() ([]netmon.Interface, error) { return interfaces(phone.Interfaces()) })
	new := &tsnet.Server{Dir: folder, Store: store{phone}, Hostname: "phone", ControlURL: control, UserLogf: func(string, ...any) {}, Logf: logs}
	if err := new.Start(); err != nil {
		new.Close()
		return err
	}
	client, err := new.LocalClient()
	if err == nil {
		// Nobody may connect to the phone.
		_, err = client.EditPrefs(context.Background(), &ipn.MaskedPrefs{Prefs: ipn.Prefs{ShieldsUp: true}, ShieldsUpSet: true})
	}
	if err != nil {
		new.Close()
		return err
	}
	server = new
	return nil
}

// Stop ends the connection. The sign-in stays.
func Stop() {
	mu.Lock()
	defer mu.Unlock()
	if server != nil {
		talk.Lock()
		if hangUp != nil {
			hangUp()
		}
		if client != nil {
			client.CloseIdleConnections()
			client = nil
		}
		talk.Unlock()
		server.Close()
		server = nil
	}
}

func running() *tsnet.Server {
	mu.Lock()
	defer mu.Unlock()
	return server
}

// SignOut takes the phone out of the private network.
func SignOut() error {
	now := running()
	if now == nil {
		return errors.New("not running")
	}
	client, err := now.LocalClient()
	if err != nil {
		return err
	}
	soon, cancel := context.WithTimeout(context.Background(), 15*time.Second)
	defer cancel()
	err = client.Logout(soon)
	Stop()
	return err
}

type device struct {
	Name     string `json:"name"`
	Host     string `json:"host"`
	Computer bool   `json:"computer"`
	Online   bool   `json:"online"`
}

type state struct {
	// One of off, starting, sign-in, approval, connected.
	Stage string `json:"stage"`
	// Tailscale's own page to sign in, once it is ready.
	Page    string   `json:"page"`
	Devices []device `json:"devices"`
}

// State says how things are, as JSON.
func State() string {
	text, _ := json.Marshal(look())
	return string(text)
}

func look() state {
	found := state{Stage: "off", Devices: []device{}}
	now := running()
	if now == nil {
		return found
	}
	client, err := now.LocalClient()
	if err != nil {
		return found
	}
	soon, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	status, err := client.Status(soon)
	if err != nil {
		return found
	}
	switch status.BackendState {
	case ipn.Running.String():
		found.Stage = "connected"
	case ipn.NeedsLogin.String():
		found.Stage = "sign-in"
	case ipn.NeedsMachineAuth.String():
		found.Stage = "approval"
	default:
		found.Stage = "starting"
	}
	if isSignIn(status.AuthURL) {
		found.Page = status.AuthURL
	}
	for _, peer := range status.Peer {
		if status.Self == nil || peer.UserID != status.Self.UserID {
			continue
		}
		host := strings.TrimSuffix(peer.DNSName, ".")
		name, _, _ := strings.Cut(host, ".")
		found.Devices = append(found.Devices, device{name, host, peer.OS == "linux", peer.Online})
	}
	sort.Slice(found.Devices, func(i, j int) bool { return found.Devices[i].Name < found.Devices[j].Name })
	return found
}

// Only Tailscale's own site is ever opened.
func isSignIn(page string) bool {
	if control != "" {
		return strings.HasPrefix(page, control)
	}
	rest, ours := strings.CutPrefix(page, signIn)
	return ours && rest != "" && !strings.ContainsFunc(rest, func(sign rune) bool {
		return !(sign >= '0' && sign <= '9' || sign >= 'a' && sign <= 'z' || sign >= 'A' && sign <= 'Z' || strings.ContainsRune("/-_", sign))
	})
}

type result struct {
	Reached bool `json:"reached"`
	// AIDirectio's page answered, not just any program.
	Home bool `json:"home"`
	// The connection to the page used X25519 with ML-KEM-768. Nothing else is accepted.
	PageSafe bool `json:"pageSafe"`
	// So did Tailscale's own connection.
	TunnelSafe bool `json:"tunnelSafe"`
	// The two devices talk to each other without a server of Tailscale between them.
	Direct bool   `json:"direct"`
	Millis int64  `json:"millis"`
	Why    string `json:"why"`
}

// Check opens AIDirectio's page at a computer in the private network and says how that went, as JSON.
func Check(host string) string {
	scheme := "https"
	if control != "" {
		// The stand-in for Tailscale's server has no certificates.
		scheme = "http"
	}
	text, _ := json.Marshal(check(host, scheme))
	return string(text)
}

func check(host string, scheme string) (found result) {
	now := running()
	if now == nil {
		found.Why = "not running"
		return found
	}
	client := web(now)
	defer client.CloseIdleConnections()
	client.Timeout = 40 * time.Second
	start := time.Now()
	answer, err := client.Get((&url.URL{Scheme: scheme, Host: host, Path: "/"}).String())
	if err != nil {
		found.Why = err.Error()
		return found
	}
	defer answer.Body.Close()
	page, _ := io.ReadAll(io.LimitReader(answer.Body, 100_000))
	found.Reached = true
	found.Millis = time.Since(start).Milliseconds()
	found.Home = answer.StatusCode == 200 && strings.Contains(string(page), "<title>AIDirectio</title>")
	found.PageSafe = answer.TLS != nil && answer.TLS.CurveID == tls.X25519MLKEM768
	if local, err := now.LocalClient(); err == nil {
		soon, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		if status, err := local.Status(soon); err == nil {
			for _, peer := range status.Peer {
				if name, _, _ := strings.Cut(host, ":"); strings.TrimSuffix(peer.DNSName, ".") == name {
					found.Direct = peer.CurAddr != ""
					found.TunnelSafe = peer.Protocol == quantumSafe || peer.Protocol == "" && peer.LastProtocol == quantumSafe
				}
			}
		}
	}
	return found
}

// Home gives the computer that a QR code belongs to, or nothing if the code isn't one of AIDirectio's.
func Home(code string) string {
	found := pairing.FindStringSubmatch(code)
	if found == nil || control == "" && !strings.HasSuffix(found[1], ".ts.net") {
		return ""
	}
	return found[1]
}

var pairing = regexp.MustCompile(`^https://([a-z0-9-]{1,63}(?:\.[a-z0-9-]{1,63}){1,5})/#p=[A-Za-z0-9_-]{43}$`)

// Listener hears an answer line by line.
type Listener interface{ Line(text string) }

// The session is a cookie. It is only in memory, and only the computer it came from gets it.
var (
	talk    sync.Mutex
	client  *http.Client
	session struct{ host, cookie string }
	hangUp  context.CancelFunc
)

const longest = 4 << 20

// Send asks the gateway at home. The answer is JSON: the text, or a word for the problem.
func Send(host, path, body string) string {
	soon, cancel := context.WithTimeout(context.Background(), 40*time.Second)
	defer cancel()
	answer := struct {
		Text    string `json:"text"`
		Problem string `json:"problem"`
	}{}
	if reply, problem := ask(soon, host, path, body); problem != "" {
		answer.Problem = problem
	} else {
		defer reply.Body.Close()
		text, err := io.ReadAll(io.LimitReader(reply.Body, longest))
		if answer.Text = string(text); err != nil {
			answer.Problem = "away"
		}
	}
	text, _ := json.Marshal(answer)
	return string(text)
}

// Talk asks a question and tells the listener every line of the answer. It ends with the answer, and gives a word for
// the problem, if there was one. HangUp ends it early, and the computer at home then stops too.
func Talk(host, path, body string, listener Listener) string {
	until, cancel := context.WithCancel(context.Background())
	defer cancel()
	talk.Lock()
	hangUp = cancel
	talk.Unlock()
	reply, problem := ask(until, host, path, body)
	if problem != "" {
		return problem
	}
	defer reply.Body.Close()
	lines := bufio.NewScanner(reply.Body)
	lines.Buffer(nil, longest)
	for lines.Scan() {
		listener.Line(lines.Text())
	}
	if lines.Err() != nil {
		return "answer-broke"
	}
	return ""
}

// HangUp ends the answer that is being written.
func HangUp() {
	talk.Lock()
	defer talk.Unlock()
	if hangUp != nil {
		hangUp()
	}
}

// Leave forgets the session.
func Leave() {
	talk.Lock()
	defer talk.Unlock()
	session.host, session.cookie = "", ""
}

func ask(until context.Context, host, path, body string) (*http.Response, string) {
	now := running()
	if now == nil {
		return nil, "away"
	}
	talk.Lock()
	if client == nil {
		client = web(now)
	}
	asking, cookie := client, ""
	if session.host == host {
		cookie = session.cookie
	}
	talk.Unlock()
	method, scheme := http.MethodPost, "https"
	if body == "" {
		method = http.MethodGet
	}
	if control != "" {
		scheme = "http"
	}
	request, err := http.NewRequestWithContext(until, method, (&url.URL{Scheme: scheme, Host: host, Path: path}).String(), strings.NewReader(body))
	if err != nil {
		return nil, "failed"
	}
	request.Header.Set("x-aidirectio", "1")
	request.Header.Set("content-type", "application/json")
	if cookie != "" {
		request.Header.Set("cookie", cookie)
	}
	reply, err := asking.Do(request)
	if err != nil {
		return nil, "away"
	}
	if reply.StatusCode/100 == 2 {
		for _, one := range reply.Cookies() {
			if one.Name == "__Host-aidirectio" {
				talk.Lock()
				session.host, session.cookie = host, one.Name+"="+one.Value
				talk.Unlock()
			}
		}
		return reply, ""
	}
	defer reply.Body.Close()
	said := struct{ Problem string }{}
	if json.NewDecoder(io.LimitReader(reply.Body, 4096)).Decode(&said) != nil || said.Problem == "" {
		said.Problem = "failed"
		// The two apps are updated apart from each other. What the gateway doesn't know came later than it did, and a
		// later gateway may answer 426 where it no longer understands this app.
		switch reply.StatusCode {
		case http.StatusBadGateway:
			said.Problem = "away"
		case http.StatusNotFound, http.StatusMethodNotAllowed:
			said.Problem = "old-home"
		case http.StatusUpgradeRequired:
			said.Problem = "old-app"
		}
	}
	return nil, said.Problem
}

// dial calls only computers in the private network. Tailscale's own Dial looks up a name it doesn't know in the
// ordinary DNS, and then goes there over the ordinary internet.
func dial(until context.Context, now *tsnet.Server, network, address string) (net.Conn, error) {
	host, port, err := net.SplitHostPort(address)
	if err != nil {
		return nil, err
	}
	local, err := now.LocalClient()
	if err != nil {
		return nil, err
	}
	// Right after the start, Tailscale doesn't know the other computers yet.
	for start := time.Now(); ; {
		status, err := local.Status(until)
		if err != nil {
			return nil, err
		}
		if status.BackendState == ipn.Running.String() {
			if to, found := place(status, host); found {
				return now.Dial(until, network, net.JoinHostPort(to.String(), port))
			}
			if time.Since(start) > 5*time.Second {
				return nil, errors.New("not in the private network")
			}
		}
		select {
		case <-until.Done():
			return nil, until.Err()
		case <-time.After(200 * time.Millisecond):
		}
	}
}

// place is the address of a computer in the private network.
func place(status *ipnstate.Status, host string) (netip.Addr, bool) {
	for _, peer := range status.Peer {
		if strings.TrimSuffix(peer.DNSName, ".") == host && len(peer.TailscaleIPs) > 0 {
			return peer.TailscaleIPs[0], true
		}
	}
	return netip.Addr{}, false
}

// All that is ever asked goes through Tailscale, with TLS 1.3 and X25519 with ML-KEM-768. Nothing else is accepted.
func web(now *tsnet.Server) *http.Client {
	return &http.Client{
		Transport: &http.Transport{
			DialContext:         func(until context.Context, network, address string) (net.Conn, error) { return dial(until, now, network, address) },
			TLSClientConfig:     &tls.Config{MinVersion: tls.VersionTLS13, CurvePreferences: []tls.CurveID{tls.X25519MLKEM768}},
			TLSHandshakeTimeout: 30 * time.Second,
			IdleConnTimeout:     60 * time.Second,
		},
		CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
	}
}

// NetworkChanged is told when the phone goes from Wi-Fi to mobile data, for example.
func NetworkChanged(name string) {
	updateRoute(name)
	if now := running(); now != nil {
		now.Sys().NetMon.Get().InjectEvent()
	}
}

func interfaces(text string) ([]netmon.Interface, error) {
	var all []struct {
		Name      string   `json:"name"`
		Index     int      `json:"index"`
		MTU       int      `json:"mtu"`
		Up        bool     `json:"up"`
		Loopback  bool     `json:"loopback"`
		Point     bool     `json:"point"`
		Multicast bool     `json:"multicast"`
		Addresses []string `json:"addresses"`
	}
	if err := json.Unmarshal([]byte(text), &all); err != nil {
		return nil, err
	}
	found := []netmon.Interface{}
	for _, one := range all {
		flags := net.Flags(0)
		for _, flag := range []struct {
			on   bool
			flag net.Flags
		}{{one.Up, net.FlagUp | net.FlagRunning}, {one.Loopback, net.FlagLoopback}, {one.Point, net.FlagPointToPoint}, {one.Multicast, net.FlagMulticast | net.FlagBroadcast}} {
			if flag.on {
				flags |= flag.flag
			}
		}
		addresses := []net.Addr{}
		for _, text := range one.Addresses {
			// Such as fe80::1%wlan0/64.
			before, length, _ := strings.Cut(text, "/")
			plain, _, _ := strings.Cut(before, "%")
			if prefix, err := netip.ParsePrefix(plain + "/" + length); err == nil {
				addresses = append(addresses, &net.IPNet{IP: prefix.Addr().AsSlice(), Mask: net.CIDRMask(prefix.Bits(), prefix.Addr().BitLen())})
			}
		}
		found = append(found, netmon.Interface{Interface: &net.Interface{Index: one.Index, MTU: one.MTU, Name: one.Name, Flags: flags}, AltAddrs: addresses})
	}
	return found, nil
}
