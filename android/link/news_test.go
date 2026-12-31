package link

import (
	"bytes"
	"encoding/base64"
	"encoding/hex"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const proofs = "testdata/"

func proof(t *testing.T, name string) []byte {
	text, err := os.ReadFile(proofs + name)
	if err != nil {
		t.Fatal(err)
	}
	return text
}

type steps func(done, all int64) bool

func (s steps) Step(done, all int64) bool { return s(done, all) }

func TestAChangeAnywhereIsNoticed(t *testing.T) {
	list, signature := proof(t, "SHA256SUMS"), proof(t, "SHA256SUMS.sig")
	key, _ := hex.DecodeString(strings.TrimSpace(string(proof(t, "key"))))
	if found, err := find(list, signature, key); err != nil || found.name != "AIDIter-9.10.0.apk" || found.version != "9.10.0" {
		t.Fatal(found, err)
	}
	for at := range list {
		changed := bytes.Clone(list)
		changed[at] ^= 1
		if genuine(changed, signature, key) {
			t.Error("list", at)
		}
	}
	about := 8 + int(signature[6])<<8 + int(signature[7])
	free := about + 2 + int(signature[about])<<8 + int(signature[about+1]) + 2
	for at := range signature {
		changed := bytes.Clone(signature)
		changed[at] ^= 1
		// This part only names the key for GnuPG and repeats two bytes of the hash.
		if genuine(list, changed, key) != (at >= about+2 && at < free) {
			t.Error("signature", at)
		}
		if genuine(list, signature[:at], key) {
			t.Error("short", at)
		}
	}
	real, _ := hex.DecodeString(owner)
	if genuine(list, signature, real) {
		t.Error("the owner didn't sign this")
	}
}

func TestTheKeyIsTheOwners(t *testing.T) {
	text, err := os.ReadFile("../../release/linux.asc")
	if err != nil {
		t.Fatal(err)
	}
	_, rest, _ := strings.Cut(string(text), "\n\n")
	key, _ := base64.StdEncoding.DecodeString(strings.ReplaceAll(rest, "\n", "")[:80])
	if hex.EncodeToString(key[21:53]) != owner {
		t.Error("another key")
	}
}

func TestVersions(t *testing.T) {
	for _, one := range [][2]string{{"0.10.0", "0.9.9"}, {"1.0.0", "0.99.99"}, {"0.5.2", "0.5.1"}} {
		if !IsNewer(one[0], one[1]) || IsNewer(one[1], one[0]) || IsNewer(one[0], one[0]) {
			t.Error(one)
		}
	}
	for _, odd := range []string{"", "9", "9.9", "9.9.9.9", "9.9.x", "9.9.9\n", "+9.9.9", "9.9.123456"} {
		if IsNewer(odd, "0.0.1") {
			t.Errorf("%q", odd)
		}
	}
}

func TestOnlyTheGenuineFileStays(t *testing.T) {
	files := map[string][]byte{"SHA256SUMS": proof(t, "SHA256SUMS"), "SHA256SUMS.sig": proof(t, "SHA256SUMS.sig"), "aiditer-v9.10.0/AIDIter-9.10.0.apk": []byte("a new version")}
	server := httptest.NewServer(http.HandlerFunc(func(answer http.ResponseWriter, asked *http.Request) {
		if file, there := files[strings.TrimPrefix(asked.URL.Path, "/")]; there {
			answer.Write(file)
		} else {
			answer.WriteHeader(404)
		}
	}))
	defer server.Close()
	before := [3]string{list, releases, owner}
	list, releases, owner = server.URL, server.URL, strings.TrimSpace(string(proof(t, "key")))
	defer func() { list, releases, owner = before[0], before[1], before[2] }()
	// Tailscale's start moves it to a folder that is gone by now.
	t.Setenv("TMPDIR", "/tmp")
	path := filepath.Join(t.TempDir(), "app")
	yes := steps(func(int64, int64) bool { return true })
	try := func(want, own string, how Steps) {
		t.Helper()
		if got := Fetch(own, path, how); got != want {
			t.Errorf("%q instead of %q", got, want)
		}
		if _, err := os.Stat(path); (err == nil) != (want == "") {
			t.Error("the file")
		}
		os.Remove(path)
	}
	if got := Newest("0.5.1"); got != `{"version":"9.10.0","problem":""}` {
		t.Error(got)
	}
	if got := Newest("9.10.0"); got != `{"version":"","problem":""}` {
		t.Error(got)
	}
	try("", "0.5.1", yes)
	try("no-newer", "9.10.0", yes)
	try("update-offline", "0.5.1", steps(func(int64, int64) bool { return false }))
	files["aiditer-v9.10.0/AIDIter-9.10.0.apk"] = []byte("a bad version")
	try("not-genuine", "0.5.1", yes)
	// A genuine list of the other app, in the wrong place.
	files["SHA256SUMS"], files["SHA256SUMS.sig"] = proof(t, "other"), proof(t, "other.sig")
	if got := Newest("0.5.1"); got != `{"version":"","problem":""}` {
		t.Error(got)
	}
	files["SHA256SUMS"] = append(proof(t, "SHA256SUMS"), '\n')
	try("not-genuine", "0.5.1", yes)
	delete(files, "SHA256SUMS")
	if got := Newest("0.5.1"); got != `{"version":"","problem":""}` {
		t.Error(got)
	}
}
