package mobileweb

import (
	"crypto/sha256"
	"log/slog"
	"net"
	"net/http"
	"net/url"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
)

// cookieName carries `<deviceId>.<token>`; no __Host- prefix, as it requires Secure, which browsers
// refuse over HTTP. Cookies are not port-scoped, so HttpOnly, SameSite=Strict and the 30-day expiry
// bound the exposure.
const (
	cookieName = "kira-space-device"
	deviceTTL  = 30 * 24 * time.Hour
	touchEvery = time.Minute
)

// Auth failure codes on the wire; the phone branches on them.
const (
	codeUnauthorized = string(ipcerr.CodeUnauthorized)
	codeRevoked      = string(ipcerr.CodeRevoked)
	codeExpired      = string(ipcerr.CodeExpired)
	codeRateLimited  = string(ipcerr.CodeRateLimited)
	codePairDenied   = string(ipcerr.CodePairingDenied)
)

// dummyHash/dummySalt give an unknown device id something to compare, so a missing row costs the
// same as a wrong token.
var (
	dummyHash = make([]byte, sha256.Size)
	dummySalt = make([]byte, tokenauth.SaltBytes)
)

type verdict int

const (
	verdictOK verdict = iota
	verdictNoCredential
	verdictInvalid
	verdictExpired
	verdictRevoked
	verdictStoreError
)

func parseCookie(r *http.Request) (deviceID, token string, ok bool) {
	c, err := r.Cookie(cookieName)
	if err != nil {
		return "", "", false
	}
	deviceID, token, ok = strings.Cut(c.Value, ".")
	return deviceID, token, ok && deviceID != "" && token != ""
}

// authenticate checks the device cookie; a store failure never rejects, so a transient error cannot
// log a phone out.
func (s *Server) authenticate(r *http.Request) (repos.MobileDeviceRow, verdict) {
	id, token, ok := parseCookie(r)
	if !ok {
		return repos.MobileDeviceRow{}, verdictNoCredential
	}
	row, found, err := s.cfg.Devices.ByID(id)
	if err != nil {
		slog.Warn("mobileweb: device lookup", "scope", "mobileweb", "device", id, "err", err)
		tokenauth.Verify(token, dummyHash, dummySalt)
		return repos.MobileDeviceRow{}, verdictStoreError
	}
	if !found {
		tokenauth.Verify(token, dummyHash, dummySalt)
		return repos.MobileDeviceRow{}, verdictInvalid
	}
	if !tokenauth.Verify(token, row.TokenHash, row.TokenSalt) {
		return repos.MobileDeviceRow{}, verdictInvalid
	}
	if row.ExpiresAt <= s.cfg.Now().UnixMilli() {
		return row, verdictExpired
	}
	if row.RevokedAt != nil {
		return row, verdictRevoked
	}
	return row, verdictOK
}

func remoteIP(r *http.Request) string {
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		return r.RemoteAddr
	}
	return host
}

// withDevice guards a handler behind device auth; failed guesses are rate limited per IP,
// authenticated devices per id.
func (s *Server) withDevice(h func(http.ResponseWriter, *http.Request, repos.MobileDeviceRow)) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		ip := remoteIP(r)
		if s.failedAuth.exhausted(ip) {
			writeRateLimited(w)
			return
		}
		dev, v := s.authenticate(r)
		switch v {
		case verdictOK:
		case verdictNoCredential:
			writeErrorT(w, http.StatusUnauthorized, codeUnauthorized, "backend.space.mobileweb.notPaired.body")
			return
		case verdictStoreError:
			writeErrorT(w, http.StatusServiceUnavailable, codeUnavailable, "backend.space.mobileweb.deviceStoreUnavailable.body")
			return
		case verdictExpired:
			s.failedAuth.allow(ip)
			clearCookie(w)
			writeErrorT(w, http.StatusUnauthorized, codeExpired, "backend.space.mobileweb.deviceExpired.body")
			return
		case verdictRevoked:
			s.failedAuth.allow(ip)
			clearCookie(w)
			writeErrorT(w, http.StatusUnauthorized, codeRevoked, "backend.space.mobileweb.deviceRevoked.body")
			return
		default:
			s.failedAuth.allow(ip)
			clearCookie(w)
			writeErrorT(w, http.StatusUnauthorized, codeUnauthorized, "backend.space.mobileweb.invalidCredentials.body")
			return
		}
		if !s.deviceRate.allow(dev.ID) {
			writeRateLimited(w)
			return
		}
		s.touch(dev.ID, ip)
		s.touchMu.Lock()
		s.expiries[dev.ID] = dev.ExpiresAt
		s.touchMu.Unlock()
		h(w, r, dev)
	}
}

func (s *Server) touch(id, ip string) {
	now := s.cfg.Now()
	s.touchMu.Lock()
	last, seen := s.touched[id]
	if seen && now.Sub(last) < touchEvery {
		s.touchMu.Unlock()
		return
	}
	s.touched[id] = now
	s.touchMu.Unlock()
	if err := s.cfg.Devices.TouchLastSeen(id, now.UnixMilli(), ip); err != nil {
		slog.Warn("mobileweb: touch last seen", "scope", "mobileweb", "device", id, "err", err)
	}
}

func setCookie(w http.ResponseWriter, deviceID, token string, maxAge time.Duration) {
	http.SetCookie(w, &http.Cookie{
		Name: cookieName, Value: deviceID + "." + token, Path: "/", MaxAge: int(maxAge / time.Second),
		HttpOnly: true, SameSite: http.SameSiteStrictMode,
	})
}

func clearCookie(w http.ResponseWriter) {
	http.SetCookie(w, &http.Cookie{
		Name: cookieName, Value: "", Path: "/", MaxAge: -1,
		HttpOnly: true, SameSite: http.SameSiteStrictMode,
	})
}

// sameOriginRequest is the CSRF check for state changes: Origin must be this server's, and Fetch
// Metadata, when sent, same-origin.
func sameOriginRequest(r *http.Request) bool {
	origin := r.Header.Get("Origin")
	if origin == "" {
		return false
	}
	u, err := url.Parse(origin)
	if err != nil || u.Scheme != "http" || !strings.EqualFold(u.Host, r.Host) {
		return false
	}
	site := r.Header.Get("Sec-Fetch-Site")
	return site == "" || site == "same-origin"
}

func isSafeMethod(m string) bool {
	return m == http.MethodGet || m == http.MethodHead || m == http.MethodOptions
}

// csrfGuard wraps state-changing routes and every WebSocket upgrade: a GET that opens a terminal is
// as dangerous as a POST.
func csrfGuard(rt route, next http.Handler) http.Handler {
	checked := rt.kind == kindUpgrade
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		if (checked || !isSafeMethod(r.Method)) && !sameOriginRequest(r) {
			writeErrorT(w, http.StatusForbidden, string(ipcerr.CodeForbidden), "backend.space.mobileweb.crossOrigin.body")
			return
		}
		next.ServeHTTP(w, r)
	})
}
