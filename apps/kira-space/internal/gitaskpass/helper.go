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

// helperFallbackTimeout applies only when KIRA_ASKPASS_TIMEOUT_MS is missing or unparseable: a
// fail-closed floor.
const helperFallbackTimeout = DefaultTimeout

// RunHelper is the askpass client; any failure exits 1 silently, success prints only the answer.
func RunHelper(args []string, env []string, stdout io.Writer) int {
	// OpenSSH sets SSH_ASKPASS_PROMPT=none (security-key touch notice) or =confirm (yes/no);
	// neither is an ordinary text prompt.
	switch lookupEnvOr(env, "SSH_ASKPASS_PROMPT", "") {
	case "none":
		// Nothing to prompt for: exit 0 without contacting the broker.
		return 0
	case "confirm":
		if len(args) < 1 {
			return 1
		}
		resp, ok := exchange(env, args[0], true)
		if !ok || !resp.OK {
			return 1
		}
		// A confirm answer is never printed: SSH_ASKPASS's contract is exit code only (0 confirmed,
		// 1 declined or unanswered).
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

// exchange sends prompt over the broker's private socket and reads the answer; ok is false on any
// transport failure, like a declined prompt.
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

// lookupEnv reads key from an env slice; the last match wins, like a real environment.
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

// lookupEnvOr is lookupEnv with a default: SSH_ASKPASS_PROMPT is legitimately absent for ordinary
// prompts.
func lookupEnvOr(env []string, key, fallback string) string {
	if v, ok := lookupEnv(env, key); ok {
		return v
	}
	return fallback
}
