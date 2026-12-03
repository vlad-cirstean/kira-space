package startupfail

import "time"

const (
	// alertTimeout bounds the osascript spawn: a wedged one cannot hold a dying app open longer.
	alertTimeout      = 60 * time.Second
	gracefulStopDelay = 2 * time.Second

	// Fallback paths, used only when LookPath cannot resolve the name; both ship there on every
	// macOS.
	osascriptFallbackPath = "/usr/bin/osascript"
	pbcopyFallbackPath    = "/usr/bin/pbcopy"

	// AppleScript lays buttons out right-to-left, so listing Copy Details first puts the default OK
	// on the right, where macOS expects it.
	buttonCopyDetails = "Copy Details"
	buttonOK          = "OK"
)

// "--" terminates osascript's option parsing, so a body starting with "-" is never read as a flag.
// `activate` foregrounds the osascript process so the alert is not buried.
func alertArgv(title, body string) []string {
	return []string{
		"-e", "on run argv",
		"-e", "activate",
		"-e", `set r to display alert (item 1 of argv) message (item 2 of argv) as critical buttons {"Copy Details", "OK"} default button "OK"`,
		"-e", "return button returned of r",
		"-e", "end run",
		"--",
		title,
		body,
	}
}
