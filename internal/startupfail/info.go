package startupfail

// Every caller supplies its own Info instead of this package reaching out for one.
type Info struct {
	// AppName is the display name headline and advice strings use ("Kira Studio" / "Kira Space").
	AppName string
	// Version is this build's version string.
	Version string
	// Each defaults to a function returning "" when nil (NewReporter), so a zero Info never panics.
	Home    func() string
	LogsDir func() string
	DbPath  func() string
}

func (i Info) home() string {
	if i.Home == nil {
		return ""
	}
	return i.Home()
}

func (i Info) logsDir() string {
	if i.LogsDir == nil {
		return ""
	}
	return i.LogsDir()
}

func (i Info) dbPath() string {
	if i.DbPath == nil {
		return ""
	}
	return i.DbPath()
}
