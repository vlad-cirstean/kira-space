package wireapp

// AnswerHost answers one host call as the backend would ask it.
var AnswerHost = (*App).host

// ExitExpected reports whether the running backend's end would pass without a test failure.
func ExitExpected(a *App) bool {
	p := a.current()
	a.mu.Lock()
	defer a.mu.Unlock()
	return p.expected
}
