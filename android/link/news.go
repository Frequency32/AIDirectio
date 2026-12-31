package link

import (
	"context"
	"crypto/ed25519"
	"crypto/sha256"
	"crypto/sha512"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"math/big"
	"net/http"
	"os"
	"regexp"
	"strconv"
	"strings"
	"time"
)

// New versions of the app. These two questions are the only ones that go over the ordinary internet, to GitHub, which
// learns the phone's internet address and nothing else. The computer's side of the same is crates/helper/src/release.rs.
var (
	// The signed list of the newest version lies in the project itself, because GitHub calls only one release the newest,
	// and that is the desktop app's. Set by tests only, like the next two.
	list = "https://raw.githubusercontent.com/Frequency32/AIDirectio/main/release/aiditer"
	// Each version has a release of its own.
	releases = "https://github.com/Frequency32/AIDirectio/releases/download"
	// The public half of the owner's key, the same as in release/linux.asc.
	owner = "a1e49f026b797cac3900997d5d1650f6d7f5a7c0057d73b3f1ab916faf5f18e6"
)

const biggest = 200 << 20

var (
	appName  = regexp.MustCompile(`^AIDIter-([0-9]{1,5}\.[0-9]{1,5}\.[0-9]{1,5})\.apk$`)
	appPrint = regexp.MustCompile(`^[0-9a-f]{64}$`)
	version  = regexp.MustCompile(`^([0-9]{1,5})\.([0-9]{1,5})\.([0-9]{1,5})$`)
	missing  = errors.New("nothing is published")
	forged   = errors.New("not genuine")
)

type app struct{ version, name, print string }

// Newest gives the newest version if it is newer than this one, as JSON, or a word for the problem.
func Newest(own string) string {
	answer := struct {
		Version string `json:"version"`
		Problem string `json:"problem"`
	}{}
	if found, err := newest(); err == nil && IsNewer(found.version, own) {
		answer.Version = found.version
	} else if err != nil && err != missing {
		answer.Problem = wordFor(err)
	}
	text, _ := json.Marshal(answer)
	return string(text)
}

// Steps hears how many bytes are there, and gives false to stop.
type Steps interface{ Step(done, all int64) bool }

// Fetch downloads the newest version to a file, and leaves it there only if it is genuine and newer. It gives a word
// for the problem, or nothing.
func Fetch(own, path string, steps Steps) string {
	found, err := newest()
	if err == nil && !IsNewer(found.version, own) {
		return "no-newer"
	}
	if err == nil {
		if err = fetch(found, path, steps); err != nil {
			os.Remove(path)
		}
	}
	if err != nil {
		return wordFor(err)
	}
	return ""
}

func wordFor(err error) string {
	if err == forged {
		return "not-genuine"
	}
	return "update-offline"
}

func fetch(found app, path string, steps Steps) error {
	until, cancel := context.WithTimeout(context.Background(), 30*time.Minute)
	defer cancel()
	body, all, err := get(until, releases+"/aiditer-v"+found.version+"/"+found.name)
	if err != nil {
		return err
	}
	defer body.Close()
	if all <= 0 || all > biggest {
		return forged
	}
	file, err := os.OpenFile(path, os.O_CREATE|os.O_TRUNC|os.O_WRONLY, 0o600)
	if err != nil {
		return err
	}
	defer file.Close()
	hash, buffer, done := sha256.New(), make([]byte, 256<<10), int64(0)
	for {
		count, err := body.Read(buffer)
		done += int64(count)
		if done > all {
			return forged
		}
		hash.Write(buffer[:count])
		if _, err := file.Write(buffer[:count]); err != nil {
			return err
		}
		if !steps.Step(done, all) {
			return errors.New("stopped")
		}
		if err == io.EOF {
			break
		}
		if err != nil {
			return err
		}
	}
	if hex.EncodeToString(hash.Sum(nil)) != found.print {
		return forged
	}
	return file.Close()
}

func newest() (app, error) {
	soon, cancel := context.WithTimeout(context.Background(), 40*time.Second)
	defer cancel()
	both := [2][]byte{}
	for place, name := range []string{"SHA256SUMS", "SHA256SUMS.sig"} {
		body, _, err := get(soon, list+"/"+name)
		if err != nil {
			return app{}, err
		}
		both[place], err = io.ReadAll(io.LimitReader(body, 64<<10))
		body.Close()
		if err != nil {
			return app{}, err
		}
	}
	key, err := hex.DecodeString(owner)
	if err != nil {
		return app{}, err
	}
	return find(both[0], both[1], key)
}

func get(until context.Context, address string) (io.ReadCloser, int64, error) {
	request, err := http.NewRequestWithContext(until, http.MethodGet, address, nil)
	if err != nil {
		return nil, 0, err
	}
	request.Header.Set("user-agent", "AIDIter")
	client := &http.Client{CheckRedirect: func(next *http.Request, before []*http.Request) error {
		if len(before) > 5 || next.URL.Scheme != "https" && control == "" {
			return errors.New("refused")
		}
		return nil
	}}
	reply, err := client.Do(request)
	if err != nil {
		return nil, 0, err
	}
	if reply.StatusCode != 200 {
		reply.Body.Close()
		if reply.StatusCode == 404 {
			return nil, 0, missing
		}
		return nil, 0, errors.New(reply.Status)
	}
	return reply.Body, reply.ContentLength, nil
}

// find gives the app named in a genuine list.
func find(list, signature []byte, key ed25519.PublicKey) (app, error) {
	if !genuine(list, signature, key) {
		return app{}, forged
	}
	all := []app{}
	for _, line := range strings.Split(string(list), "\n") {
		print, name, _ := strings.Cut(line, "  ")
		if parts := appName.FindStringSubmatch(name); parts != nil && appPrint.MatchString(print) {
			all = append(all, app{parts[1], name, print})
		}
	}
	// Two would leave open which one is meant.
	if len(all) > 1 {
		return app{}, forged
	}
	if len(all) == 0 {
		return app{}, missing
	}
	return all[0], nil
}

// IsNewer compares two versions such as 1.20.3. Anything else is never newer.
func IsNewer(one, other string) bool {
	a, b := version.FindStringSubmatch(one), version.FindStringSubmatch(other)
	if a == nil || b == nil {
		return false
	}
	for place := 1; place <= 3; place++ {
		x, _ := strconv.Atoi(a[place])
		y, _ := strconv.Atoi(b[place])
		if x != y {
			return x > y
		}
	}
	return false
}

// genuine checks a signature as GnuPG writes it (RFC 4880, version 4, over a file, Ed25519 with SHA-512). Every other
// kind is refused. Which key it names doesn't matter: only ours is tried.
func genuine(text, packet []byte, key ed25519.PublicKey) bool {
	if len(key) != ed25519.PublicKeySize || len(packet) < 10 || packet[0] != 0x88 || int(packet[1]) != len(packet)-2 {
		return false
	}
	body := packet[2:]
	if [4]byte(body) != [4]byte{4, 0, 22, 10} {
		return false
	}
	about := 6 + int(binary.BigEndian.Uint16(body[4:]))
	if len(body) < about+2 {
		return false
	}
	// Not signed, so it isn't read. Then two bytes of the hash.
	at := about + 2 + int(binary.BigEndian.Uint16(body[about:])) + 2
	signature := make([]byte, 64)
	for half := 0; half < 64; half += 32 {
		if len(body) < at+2 {
			return false
		}
		bits := int(binary.BigEndian.Uint16(body[at:]))
		size := (bits + 7) / 8
		if at += 2; size > 32 || len(body) < at+size {
			return false
		}
		// Its length has exactly one right way to be written.
		if new(big.Int).SetBytes(body[at:at+size]).BitLen() != bits {
			return false
		}
		copy(signature[half+32-size:], body[at:at+size])
		at += size
	}
	if at != len(body) {
		return false
	}
	hash := sha512.New()
	hash.Write(text)
	hash.Write(body[:about])
	hash.Write([]byte{4, 0xff})
	hash.Write(binary.BigEndian.AppendUint32(nil, uint32(about)))
	return ed25519.Verify(key, hash.Sum(nil), signature)
}
