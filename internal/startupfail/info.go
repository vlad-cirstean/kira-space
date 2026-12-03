package startupfail

// Every caller supplies its own Info instead of this package reaching out for one.
type Info struct {
	// AppName is the display name every rendered headline/advice string names itself by ("Kira
	// Studio" / "Kira Space") — previously hardcoded here, now supplied per call.
	AppName string
	// Version is this build's version string — previously buildinfo.Version, read directly.
	Version string
	// Each defaults to a function returning "" when left nil (NewReporter), so a zero-value Info never
	// panics — it renders an empty path, same as an empty string literal would have.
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
