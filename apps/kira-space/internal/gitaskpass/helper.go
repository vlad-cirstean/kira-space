package gitaskpass

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"strconv"
	"strings"
	"time"
)

// helperFallbackTimeout is used only when KIRA_ASKPASS_TIMEOUT_MS is missing or unparseable — a
// broker that set it correctly always wins; this is a fail-closed floor, not the normal path.
const helperFallbackTimeout = DefaultTimeout

// RunHelper is the askpass helper's client half, dispatched by main.go's askpass subcommand before anything
// Wails-related runs. Fails closed: any missing env, malformed response or deadline exits 1 with no output,
// since git treats a non-zero askpass exit as fatal with no retry. Prints only the answer, only on success.
func RunHelper(args []string, env []string, stdout io.Writer) int {
	// OpenSSH sets SSH_ASKPASS_PROMPT=none for a security-key touch notification (no answer expected) and
	// =confirm for a yes/no question; neither is an ordinary masked text prompt.
	switch lookupEnvOr(env, "SSH_ASKPASS_PROMPT", "") {
	case "none":
		// Nothing to prompt for at all — exit 0 without contacting the broker.
		return 0
	case "confirm":
		if len(args) < 1 {
			return 1
		}
		resp, ok := exchange(env, args[0], true)
		if !ok || !resp.OK {
			return 1
		}
		// A confirm prompt's own answer text is never printed — SSH_ASKPASS's own contract for
		// this variant is exit code only (0 = confirmed, 1 = declined/not answered).
		return 0
	}

	if len(args) < 1 {
		return 1
	}
	resp, ok := exchange(env, args[0], false)
	if !ok || !resp.OK {
		return 1
	}
	if _, err := fmt.Fprintln(stdout, resp.Answer); err != nil {
		return 1
	}
	return 0
}

// exchange dials the broker's private socket, sends prompt and reads the answer. ok is false for any
// transport failure, indistinguishable from a declined prompt: RunHelper's fail-closed contract.
func exchange(env []string, prompt string, confirm bool) (resp socketResponse, ok bool) {
	sockPath, has := lookupEnv(env, "KIRA_ASKPASS_SOCK")
	if !has || sockPath == "" {
		return socketResponse{}, false
	}
	token, has := lookupEnv(env, "KIRA_ASKPASS_TOKEN")
	if !has || token == "" {
		return socketResponse{}, false
	}
	opID, has := lookupEnv(env, "KIRA_ASKPASS_OPID")
	if !has || opID == "" {
		return socketResponse{}, false
	}

	timeout := helperFallbackTimeout
	if raw, has := lookupEnv(env, "KIRA_ASKPASS_TIMEOUT_MS"); has {
		if ms, err := strconv.ParseInt(raw, 10, 64); err == nil && ms > 0 {
			timeout = time.Duration(ms) * time.Millisecond
		}
	}
	deadline := time.Now().Add(timeout)

	dialer := net.Dialer{Deadline: deadline}
	conn, err := dialer.Dial("unix", sockPath)
	if err != nil {
		return socketResponse{}, false
	}
	defer conn.Close()
	if err := conn.SetDeadline(deadline); err != nil {
		return socketResponse{}, false
	}

	reqBytes, err := json.Marshal(socketRequest{Token: token, OpID: opID, Prompt: prompt, Confirm: confirm})
	if err != nil {
		return socketResponse{}, false
	}
	reqBytes = append(reqBytes, '\n')
	if _, err := conn.Write(reqBytes); err != nil {
		return socketResponse{}, false
	}

	line, err := bufio.NewReader(conn).ReadString('\n')
	if err != nil {
		return socketResponse{}, false
	}
	if err := json.Unmarshal([]byte(line), &resp); err != nil {
		return socketResponse{}, false
	}
	return resp, true
}

// lookupEnv reads key out of an env slice shaped like os.Environ() — the last match wins, mirroring
// how a real process environment shadows an earlier entry with a later one.
func lookupEnv(env []string, key string) (string, bool) {
	prefix := key + "="
	value, found := "", false
	for _, e := range env {
		if v, ok := strings.CutPrefix(e, prefix); ok {
			value, found = v, true
		}
	}
	return value, found
}

// lookupEnvOr is lookupEnv with a default for the not-present case — SSH_ASKPASS_PROMPT is legitimately
// absent for the ordinary (non-FIDO, non-confirm) prompt case, which is not a failure the way a
// missing KIRA_ASKPASS_* variable is.
func lookupEnvOr(env []string, key, fallback string) string {
	if v, ok := lookupEnv(env, key); ok {
		return v
	}
	return fallback
}
